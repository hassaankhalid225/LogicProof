#!/usr/bin/env bash
# Runs a command against a throwaway PostgreSQL cluster (ADR-0044, ADR-0051; `just test-pg`).
#
# initdb in a fresh temporary folder, listens on 127.0.0.1 and a random high port only, trust
# authentication (nobody else can reach it during the run), fsync off (test data only).
# The cluster is stopped and its folder removed when the command ends, also on failure or
# Ctrl-C. Exports LP_TEST_PG_URL (superuser) for the command; the tests create one database per
# test and a login role `lp_test_app` without privileges of its own.
#
# TLS (ADR-0051; set LP_TEST_PG_TLS=0 to switch it off): with `openssl` on the PATH the script
# makes a throwaway test CA, a server certificate for the name db.lp-test.internal only (signed
# by that CA) and a second, unrelated CA; the cluster then accepts TCP connections over TLS only
# (pg_hba `hostssl`; plain TCP is rejected), and LP_TEST_PG_URL is
#   postgres://postgres@db.lp-test.internal:<port>/postgres?sslmode=verify-full&sslrootcert=<ca>&hostaddr=127.0.0.1
# so every test (and `just e2e-pg`) checks the server certificate and its name. A second
# cluster without TLS (LP_TEST_PG_PLAIN_PORT) lets the tests show that verify-full refuses a
# plain-text server. Also exported: LP_TEST_PG_TLS_DIR (ca.crt, wrong-ca.crt),
# LP_TEST_PG_TLS_HOST, LP_TEST_PG_PORT. No key or certificate outlives the run.
#
# PGBIN: folder of initdb/pg_ctl (default: the newest /usr/lib/postgresql/*/bin).
set -euo pipefail

PGBIN=${PGBIN:-$(ls -d /usr/lib/postgresql/*/bin 2>/dev/null | sort -V | tail -1 || true)}
if [ -z "${PGBIN}" ] || [ ! -x "${PGBIN}/initdb" ]; then
    echo "with-temp-cluster: PostgreSQL server binaries not found (Debian/Ubuntu: apt-get install -y postgresql); or set PGBIN" >&2
    exit 2
fi
if [ "$#" -eq 0 ]; then
    echo "usage: with-temp-cluster.sh <command> [args...]" >&2
    exit 2
fi

tmp=$(mktemp -d "${TMPDIR:-/tmp}/lp-pg.XXXXXX")
port=${LP_TEST_PG_PORT:-$((20000 + RANDOM % 20000))}
plain_port=$((port + 1))
tls=0
if [ "${LP_TEST_PG_TLS:-1}" != 0 ] && command -v openssl >/dev/null 2>&1; then
    tls=1
fi

as_pg() {
    # initdb refuses to run as root: run the server as the `postgres` system user then.
    if [ "$(id -u)" = 0 ]; then
        runuser -u postgres -- "$@"
    else
        "$@"
    fi
}

cleanup() {
    for d in data plain; do
        [ -d "${tmp}/${d}" ] && as_pg "${PGBIN}/pg_ctl" -D "${tmp}/${d}" -m immediate -w stop >/dev/null 2>&1 || true
    done
    rm -rf "${tmp}"
}
trap cleanup EXIT INT TERM

if [ "$(id -u)" = 0 ]; then
    chown postgres "${tmp}"
fi

# Throwaway CAs and the server certificate (X.509 v3, as rustls/webpki require).
make_tls() {
    local d="${tmp}/tls"
    mkdir -p "${d}"
    (
        cd "${d}"
        for ca in ca wrong-ca; do
            openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 2 \
                -subj "/CN=LogicProof ${ca} (throwaway test)" -keyout "${ca}.key" -out "${ca}.crt" \
                -addext basicConstraints=critical,CA:TRUE -addext keyUsage=critical,keyCertSign,cRLSign \
                2>/dev/null
        done
        openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes \
            -subj "/CN=db.lp-test.internal" -keyout server.key -out server.csr 2>/dev/null
        printf '%s\n' "basicConstraints=critical,CA:FALSE" "keyUsage=critical,digitalSignature" \
            "extendedKeyUsage=serverAuth" "subjectAltName=DNS:db.lp-test.internal" > server.ext
        openssl x509 -req -in server.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 2 \
            -extfile server.ext -out server.crt 2>/dev/null
        rm -f ca.key wrong-ca.key server.csr server.ext ca.srl
        chmod 600 server.key
    )
    if [ "$(id -u)" = 0 ]; then
        chown postgres "${d}/server.key"
    fi
    chmod 755 "${d}"
}

start_cluster() { # <name> <port> <ssl on|off>
    local dir="${tmp}/$1"
    as_pg "${PGBIN}/initdb" -D "${dir}" -U postgres -A trust -E UTF8 --locale=C --no-sync >/dev/null
    local opts="-c listen_addresses=127.0.0.1 -p $2 -k ${tmp} -c fsync=off -c max_connections=200"
    if [ "$3" = on ]; then
        opts="${opts} -c ssl=on -c ssl_cert_file=${tmp}/tls/server.crt -c ssl_key_file=${tmp}/tls/server.key"
        # TCP only over TLS; the Unix socket (pg_ctl) stays as it is.
        sed -i -E 's/^host(\s)/hostssl\1/' "${dir}/pg_hba.conf"
    fi
    as_pg "${PGBIN}/pg_ctl" -D "${dir}" -l "${tmp}/$1.log" -w -o "${opts}" start >/dev/null
}

if [ "${tls}" = 1 ]; then
    make_tls
    start_cluster data "${port}" on
    start_cluster plain "${plain_port}" off
    export LP_TEST_PG_TLS_DIR="${tmp}/tls"
    export LP_TEST_PG_TLS_HOST=db.lp-test.internal
    export LP_TEST_PG_PORT="${port}"
    export LP_TEST_PG_PLAIN_PORT="${plain_port}"
    export LP_TEST_PG_URL="postgres://postgres@db.lp-test.internal:${port}/postgres?sslmode=verify-full&sslrootcert=${tmp}/tls/ca.crt&hostaddr=127.0.0.1"
    echo "with-temp-cluster: $("${PGBIN}/postgres" --version) on 127.0.0.1:${port} (TLS only, verify-full; plain-text cluster on ${plain_port}) (${tmp})" >&2
else
    start_cluster data "${port}" off
    export LP_TEST_PG_URL="postgres://postgres@127.0.0.1:${port}/postgres"
    echo "with-temp-cluster: $("${PGBIN}/postgres" --version) on 127.0.0.1:${port} (no TLS) (${tmp})" >&2
fi

set +e
"$@"
status=$?
set -e
exit "${status}"
