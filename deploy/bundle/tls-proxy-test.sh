#!/usr/bin/env bash
# TLS reverse-proxy test (ADR-0030 condition 4; deploy/README.md "TLS reverse proxy").
#
# Installs the offline bundle on a stock Ubuntu 24.04 image with systemd as PID 1 (as
# container-install-test.sh does), puts the distribution's nginx in front of lp-server with
# deploy/proxy/nginx/logicproof.conf (only the host name and certificate paths replaced) and a
# self-signed TEST certificate for logicproof.test, sets "behind_tls": true and
# "allowed_hosts", and checks from outside the container (the Docker host) and inside it:
#   listeners       lp-server listens on 127.0.0.1:8080 only; nginx on 80 and 443
#   plain-http      lp-server's port is not reachable from outside; port 80 only redirects
#   https           health, web app and API over HTTPS with the test CA
#   headers         HSTS (proxy) and lp-server's security headers pass the proxy
#   cookie          the session cookie is __Host-lp_session with Secure, HttpOnly,
#                   SameSite=Strict, Path=/
#   host-checks     another Host via the proxy: 421; another SNI: handshake refused; another
#                   Host directly at lp-server: 421 host.not-allowed
#   login-limit     nginx limit_req answers 429 to a login burst
#   journey         smoke.py over HTTPS: project, analysis job, submit, approval with
#                   re-authentication, record download; the record verifies offline
#
# Why nginx: the README's examples already use nginx (proxy_pass, limit_req); nginx is in the
# base repositories of Ubuntu and Debian (and RHEL 9 AppStream, UNVERIFIED here), and is the
# proxy most sites already operate. Caddy would also work but is not in every base
# repository (UNVERIFIED for RHEL) and adds its own certificate automation, which an
# offline plant network does not use.
#
# NOT a VM and not a site PKI: same caveats as container-install-test.sh; the certificate is
# a throwaway self-signed one.
#
# Usage: deploy/bundle/tls-proxy-test.sh [<bundle.tar.gz> [<public key> [<kit.tar.gz>]]]
#   defaults: newest dist/logicproof-*.tar.gz, dist/TEST-KEY.pub, dist/logicproof-clean-vm-kit.tar.gz
# Environment: LP_BASE_IMAGE (override docker.io/library/ubuntu:24.04), LP_KEEP=1 (keep the
#   container and image).
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
TAR="${1:-$(ls -t "$ROOT"/dist/logicproof-[0-9]*.tar.gz 2>/dev/null | head -n 1)}"
PUB="${2:-$ROOT/dist/TEST-KEY.pub}"
KITTAR="${3:-$ROOT/dist/logicproof-clean-vm-kit.tar.gz}"
CONF="$ROOT/deploy/proxy/nginx/logicproof.conf"
for f in "$TAR" "$TAR.sha256" "$PUB" "$KITTAR" "$CONF"; do
    [ -f "$f" ] || { echo "tls-proxy-test: $f missing (just bundle, just clean-vm-kit)" >&2; exit 2; }
done
command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1 \
    || { echo "tls-proxy-test: needs a running Docker daemon" >&2; exit 2; }
command -v curl >/dev/null 2>&1 || { echo "tls-proxy-test: needs curl on the host" >&2; exit 2; }

BASE="${LP_BASE_IMAGE:-docker.io/library/ubuntu:24.04}"
IMAGE="logicproof-tls-proxy-ubuntu2404:test"
NAME="lp-tls-proxy-$$"
HOSTNAME_TLS=logicproof.test
W=$(mktemp -d "${TMPDIR:-/tmp}/lp-tls-proxy.XXXXXX")
cleanup() {
    if [ "${LP_KEEP:-0}" != 1 ]; then
        docker rm -f "$NAME" >/dev/null 2>&1 || true
        docker rmi "$IMAGE" >/dev/null 2>&1 || true
    fi
    rm -rf "$W"
}
trap cleanup EXIT

# Image: stock Ubuntu 24.04 + systemd, sudo, python3, curl, nginx, openssl, iproute2.
cat > "$W/Dockerfile" <<DOCKERFILE
FROM $BASE
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    systemd systemd-sysv dbus sudo python3 curl procps ca-certificates nginx openssl iproute2 \
    && apt-get clean && rm -rf /var/lib/apt/lists/*
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
DOCKERFILE
BUILD_ARGS=()
for v in HTTPS_PROXY https_proxy HTTP_PROXY http_proxy NO_PROXY no_proxy; do
    [ -z "${!v:-}" ] || BUILD_ARGS+=(--build-arg "$v")
done
echo "tls-proxy-test: image $IMAGE from $BASE"
docker build --network host -q "${BUILD_ARGS[@]}" -t "$IMAGE" "$W" >/dev/null

docker run -d --name "$NAME" --privileged --cgroupns=host -v /sys/fs/cgroup:/sys/fs/cgroup:rw \
    --tmpfs /run --tmpfs /run/lock --tmpfs /tmp "$IMAGE" >/dev/null
st=unknown
for _ in $(seq 1 60); do
    st=$(docker exec "$NAME" systemctl is-system-running 2>/dev/null || true)
    case "$st" in running|degraded) break ;; esac
    sleep 1
done
IP=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "$NAME")
echo "tls-proxy-test: booted (system state: $st; address $IP)"

ex() { docker exec -i -w /root/lp "$NAME" bash -c "$1"; }
NPASS=0; NFAIL=0
row() { printf '%-5s %-14s %s\n' "$1" "$2" "$3" | tee -a "$W/report.txt"
    case "$1" in PASS) NPASS=$((NPASS + 1)) ;; FAIL) NFAIL=$((NFAIL + 1)) ;; esac; }
die() { echo "tls-proxy-test: FAILED at: $1" >&2; [ -f "${2:-/nonexistent}" ] && sed 's/^/  /' "$2" >&2; exit 1; }

# Install (README Install steps 1-3) and the first administrator.
TARNAME=$(basename "$TAR"); BN=${TARNAME%.tar.gz}
KITNAME=$(basename "$KITTAR"); KITDIR=${KITNAME%.tar.gz}
docker exec "$NAME" install -d -m 0700 /root/lp
docker cp "$TAR" "$NAME:/root/lp/" && docker cp "$TAR.sha256" "$NAME:/root/lp/" \
    && docker cp "$PUB" "$NAME:/root/lp/release.pub" && docker cp "$KITTAR" "$NAME:/root/lp/" \
    && docker cp "$CONF" "$NAME:/root/lp/logicproof.conf" || die copy
ex "sha256sum -c $TARNAME.sha256 && tar -xzf $TARNAME && tar -xzf $KITNAME \
    && ./$BN/bin/logicproof verify-bundle --pubkey release.pub $BN && cd $BN && ./install.sh" \
    > "$W/install.txt" 2>&1 || die install "$W/install.txt"
PW=$(python3 -c 'import secrets; print(secrets.token_urlsafe(24))')
users() {
    printf '%s\n%s\n%s\n' "$PW" "$PW" "$PW" | ex 'systemctl stop logicproof
B=/opt/logicproof/current/bin/lp-server; C=/etc/logicproof/server.json
for u in admin:Site_admin:--admin alice:Author: bob:Approver:; do
  IFS=: read -r n d a <<< "$u"; IFS= read -r PW
  printf "%s\n" "$PW" | runuser -u logicproof -- $B user-add --config $C --username $n --display-name "${d/_/ }" $a || exit 1
done'
}
users > "$W/users.txt" 2>&1 || die "user-add" "$W/users.txt"

# TLS: test certificate, nginx with the example configuration, lp-server behind_tls.
ex "set -e
install -d -m 0750 /etc/nginx/tls
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 2 \
  -subj /CN=$HOSTNAME_TLS -addext subjectAltName=DNS:$HOSTNAME_TLS \
  -keyout /etc/nginx/tls/logicproof.key -out /etc/nginx/tls/logicproof.crt 2>/dev/null
chmod 0600 /etc/nginx/tls/logicproof.key
rm -f /etc/nginx/sites-enabled/default
sed -e 's/logicproof\.plant\.example/$HOSTNAME_TLS/g' logicproof.conf > /etc/nginx/conf.d/logicproof.conf
echo '127.0.0.1 $HOSTNAME_TLS' >> /etc/hosts
python3 -I - <<'PY'
import json
p = '/etc/logicproof/server.json'
c = json.load(open(p))
c['behind_tls'] = True
c['allowed_hosts'] = ['$HOSTNAME_TLS', 'localhost', '127.0.0.1']
json.dump(c, open(p, 'w'), indent=2)
PY
nginx -t
systemctl enable --now logicproof
systemctl restart nginx
for i in \$(seq 1 100); do curl -sf http://127.0.0.1:8080/healthz >/dev/null && exit 0; sleep 0.1; done; exit 1" \
    > "$W/tls-setup.txt" 2>&1 || { docker exec "$NAME" journalctl -u logicproof -u nginx --no-pager | tail -n 30 > "$W/journal.txt"; cat "$W/journal.txt" >> "$W/tls-setup.txt"; die "TLS setup" "$W/tls-setup.txt"; }
docker cp "$NAME:/etc/nginx/tls/logicproof.crt" "$W/ca.crt"
NGINX=$(ex 'nginx -v 2>&1')
echo "tls-proxy-test: $NGINX; $(ex 'openssl version')"

# From outside (the Docker host): only the proxy.
H=(--resolve "$HOSTNAME_TLS:443:$IP" --resolve "$HOSTNAME_TLS:80:$IP" --cacert "$W/ca.crt" --noproxy '*' -s --max-time 10)
U="https://$HOSTNAME_TLS"

L=$(ex 'ss -Hltnp')
if printf '%s\n' "$L" | grep 'lp-server' | awk '{print $4}' | grep -qvx '127.0.0.1:8080'; then
    row FAIL listeners "lp-server listens beyond 127.0.0.1:8080: $(printf '%s\n' "$L" | grep lp-server | tr -s ' ')"
elif printf '%s\n' "$L" | grep -q '127.0.0.1:8080.*lp-server' && printf '%s\n' "$L" | grep -q ':443 .*nginx' \
    && printf '%s\n' "$L" | grep -q ':80 .*nginx'; then
    row PASS listeners "lp-server 127.0.0.1:8080 only; nginx :80 and :443"
else
    row FAIL listeners "unexpected listeners: $(printf '%s' "$L" | tr -s ' ' | paste -sd ';' -)"
fi

rc=0; curl --noproxy '*' -s --max-time 5 -o /dev/null "http://$IP:8080/healthz" || rc=$?
if [ "$rc" -ne 0 ]; then row PASS plain-http "http://$IP:8080 not reachable from outside (curl exit $rc)"
else row FAIL plain-http "lp-server answered plain HTTP from outside on $IP:8080"; fi
R=$(curl "${H[@]}" -D - -o "$W/p80.txt" "http://$HOSTNAME_TLS/api/v1/me" || true)
if printf '%s' "$R" | grep -qi '^HTTP/1.1 301' && printf '%s' "$R" | grep -qi "^location: https://$HOSTNAME_TLS/api/v1/me" \
    && ! printf '%s' "$R" | grep -qi '^content-security-policy\|^set-cookie'; then
    row PASS plain-http "port 80 answers only 301 -> https (no lp-server response, no cookie)"
else row FAIL plain-http "port 80: $(printf '%s' "$R" | tr -d '\r' | paste -sd ';' -)"; fi

if curl "${H[@]}" -f "$U/healthz" -o "$W/health.txt" && curl "${H[@]}" -f "$U/" -o "$W/index.html" \
    && grep -q '<div id="root">\|<html' "$W/index.html"; then
    row PASS https "health and web app over HTTPS with the test CA (TLS verified)"
else row FAIL https "health or web app over HTTPS"; fi
TLSV=$(curl "${H[@]}" -o /dev/null -w '%{http_version} %{ssl_verify_result}' "$U/healthz" || true)
row INFO https "HTTP version and verify result: $TLSV"

HD=$(curl "${H[@]}" -D - -o /dev/null "$U/" | tr -d '\r')
HA=$(curl "${H[@]}" -D - -o /dev/null "$U/api/v1/me" | tr -d '\r')
miss=""
for h in 'strict-transport-security: max-age=31536000' "content-security-policy: default-src 'self'" \
    'x-content-type-options: nosniff' 'x-frame-options: DENY' 'referrer-policy: no-referrer' \
    'cross-origin-opener-policy: same-origin' 'cross-origin-resource-policy: same-origin'; do
    printf '%s\n' "$HD" | grep -qi "^$h" || miss="$miss [$h]"
done
printf '%s\n' "$HA" | grep -qi '^cache-control: no-store' || miss="$miss [api cache-control: no-store]"
printf '%s\n' "$HA" | grep -qi '^strict-transport-security' || miss="$miss [api hsts]"
if printf '%s\n' "$HD" | grep -qi '^server: nginx/'; then miss="$miss [server version shown]"; fi
if [ -z "$miss" ]; then row PASS headers "HSTS from the proxy; CSP, nosniff, DENY, no-referrer, COOP, CORP from lp-server; API no-store"
else row FAIL headers "missing:$miss"; fi

curl "${H[@]}" -D "$W/login.h" -o "$W/login.json" -H 'Content-Type: application/json' \
    --data "{\"username\":\"admin\",\"password\":\"$PW\"}" "$U/api/v1/session" || true
CK=$(tr -d '\r' < "$W/login.h" | grep -i '^set-cookie:' || true)
if grep -q '^HTTP/[0-9.]* 200' "$W/login.h" && printf '%s' "$CK" | grep -q '__Host-lp_session=' \
    && printf '%s' "$CK" | grep -q '; Secure' && printf '%s' "$CK" | grep -q 'HttpOnly' \
    && printf '%s' "$CK" | grep -q 'SameSite=Strict' && printf '%s' "$CK" | grep -q 'Path=/'; then
    row PASS cookie "login over HTTPS: $(printf '%s' "$CK" | sed -E 's/=[A-Za-z0-9_-]{16,}/=<token>/')"
else row FAIL cookie "login: $(head -n 1 "$W/login.h" | tr -d '\r'); $CK"; fi

C1=$(curl "${H[@]}" -o /dev/null -w '%{http_code}' -H 'Host: evil.example' "$U/api/v1/me" || true)
rc=0; curl --resolve "evil.example:443:$IP" --cacert "$W/ca.crt" --noproxy '*' -s --max-time 5 -o /dev/null https://evil.example/ || rc=$?
C3=$(ex 'curl -s -o /dev/null -w "%{http_code}" -H "Host: evil.example" http://127.0.0.1:8080/api/v1/me; echo; curl -s -H "Host: evil.example" http://127.0.0.1:8080/api/v1/me')
C4=$(ex "curl -s -o /dev/null -w '%{http_code}' -H 'Host: $HOSTNAME_TLS' http://127.0.0.1:8080/healthz")
if [ "$C1" = 421 ] && [ "$rc" -ne 0 ] && printf '%s' "$C3" | head -n 1 | grep -qx 421 \
    && printf '%s' "$C3" | grep -q 'host.not-allowed' && [ "$C4" = 200 ]; then
    row PASS host-checks "proxy: Host evil.example -> 421, SNI evil.example -> handshake refused (curl $rc); lp-server: Host evil.example -> 421 host.not-allowed, Host $HOSTNAME_TLS -> 200"
else row FAIL host-checks "proxy Host: $C1; SNI curl exit $rc; direct: $(printf '%s' "$C3" | head -c 200); allowed: $C4"; fi

# Distinct user names, so that lp-server's own per-account lockout (429 auth.locked) does not
# answer; a 429 counts for the proxy only when its body is nginx's HTML page, not a problem
# document from lp-server.
codes=""
for i in $(seq 1 25); do
    c=$(curl "${H[@]}" -o "$W/limit.$i" -w '%{http_code}' -H 'Content-Type: application/json' \
        --data "{\"username\":\"no-such-user-$i\",\"password\":\"wrong password\"}" "$U/api/v1/session" || true)
    if [ "$c" = 429 ]; then
        if grep -q '<html>' "$W/limit.$i" && ! grep -q 'auth.locked' "$W/limit.$i"; then c=429-proxy; else c=429-lp-server; fi
    fi
    codes="$codes $c"
done
SUM=$(printf '%s\n' $codes | sort | uniq -c | awk '{printf "%s x%s ", $2, $1}')
if printf '%s' "$codes" | grep -q '429-proxy'; then
    row PASS login-limit "25 rapid failed logins, distinct names: $SUM"
else row FAIL login-limit "no 429 from the proxy: $SUM"; fi

# Full journey through the proxy (inside the container: client 127.0.0.1, its own limit bucket).
ex 'set -e; IN=$(python3 -I -c "import json; print(json.load(open(\"/etc/logicproof/server.json\"))[\"input_root\"])")
cp -R '"$KITDIR"'/fixture/press "$IN/press-tls" && chown -R root:logicproof "$IN/press-tls"
find "$IN/press-tls" -type d -exec chmod 0750 {} + && find "$IN/press-tls" -type f -exec chmod 0640 {} +' \
    > "$W/inputs.txt" 2>&1 || die inputs "$W/inputs.txt"
if printf '%s\n' "$PW" | ex "mkdir -p out && SSL_CERT_FILE=/etc/nginx/tls/logicproof.crt python3 -I $KITDIR/smoke.py \
    --base https://$HOSTNAME_TLS --password - --out out --admin admin --author alice --approver bob --input press-tls" \
    > "$W/smoke.txt" 2>&1; then
    row PASS journey "smoke over https://$HOSTNAME_TLS: $(grep -o 'verdict counts: .*' "$W/smoke.txt")"
    IN=$(ex 'python3 -I -c "import json; print(json.load(open(\"/etc/logicproof/server.json\"))[\"input_root\"])"')
    if ex "/opt/logicproof/current/bin/logicproof verify --pubkey out/server.pub --old $IN/press-tls/old --new $IN/press-tls/new \
        --register $IN/press-tls/register.json --hints $IN/press-tls/hints.json out/record.json" > "$W/verify.txt" 2>&1; then
        row PASS journey "record downloaded through the proxy verifies offline: $(grep -E '^Result' "$W/verify.txt")"
    else row FAIL journey "record verify: $(tail -n 3 "$W/verify.txt" | paste -sd ';' -)"; fi
else
    row FAIL journey "smoke: $(tail -n 3 "$W/smoke.txt" | paste -sd ';' -)"
fi
sed 's/^/  /' "$W/smoke.txt"

echo "tls-proxy-test: $NPASS passed, $NFAIL failed (bundle $TARNAME; $NGINX)"
[ "$NFAIL" -eq 0 ]
