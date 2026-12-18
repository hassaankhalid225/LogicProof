# LogicProof on-premises operation (Linux, single host)

This guide is for the IT or OT administrator who installs and runs LogicProof at a machine
builder's site. LogicProof is a decision-support tool. It flags which safety functions a PLC
code change touches and produces signed evidence for a human review. It does not certify
anything, and running it as described here does not by itself make a machine or a process
conform to any regulation.

Contents: [What is in the bundle](#what-is-in-the-bundle) · [Install](#install) ·
[First administrator](#first-administrator) · [TLS reverse proxy](#tls-reverse-proxy) ·
[Configuration](#configuration) · [Sandbox status](#sandbox-status) · [Logs](#logs) ·
[Backup and restore](#backup-and-restore) · [Keys](#keys) · [Upgrade](#upgrade) ·
[Uninstall](#uninstall) · [Retention](#retention) · [SBOM and VEX](#sbom-and-vex) ·
[Building a bundle](#building-a-bundle) · [Windows](#windows-manual-steps)

**No network by design.** `lp-server` and `lp-analyzer` make no outbound connections and
send no telemetry. The installer makes no network connection. Customer PLC projects stay
on this host.

## What is in the bundle

`logicproof-<version>-<target>.tar.gz` unpacks to one folder:

| Path | Content |
|---|---|
| `bin/logicproof` | CLI: verify records and bundles, keygen, audit-log tools |
| `bin/lp-server` | HTTP server (API + web app), loopback by default |
| `bin/lp-analyzer` | Analysis worker; `lp-server` starts one sandboxed process per job |
| `web/` | Built web app (served by `lp-server`) |
| `locales/` | English and German message files |
| `config/server.json` | Safe default configuration (see [Configuration](#configuration)) |
| `systemd/logicproof.service` | Hardened systemd unit |
| `install.sh`, `uninstall.sh` | Offline installer and uninstaller (POSIX `sh`) |
| `sbom/*.cdx.json` | CycloneDX 1.5 SBOMs: one per binary, one for the web app |
| `vex/logicproof.openvex.json` | OpenVEX document (see [SBOM and VEX](#sbom-and-vex)) |
| `VERSION`, `LICENSE`, `README.md` | Version, source commit, build time; licence; this guide |
| `SHA256SUMS` | SHA-256 of every other file |
| `MANIFEST.dsse.json` | Ed25519-signed manifest (DSSE envelope, in-toto Statement v1) |

Prerequisites on the host: Linux x86-64 with glibc, systemd (optional), coreutils
(`sha256sum`), `useradd`, `bash` (for the commands below). The analyzer sandbox needs Landlock
(kernel 5.13 or later with Landlock enabled; full file-system coverage needs ABI 3, kernel 6.2
or later) and seccomp. See [Sandbox status](#sandbox-status).

The binaries need the glibc version the bundle was built for, or later: `VERSION` names it
(`glibc_min=`), and `install.sh` refuses an older host before it changes anything. Check the
host with `getconf GNU_LIBC_VERSION`. Bundles built with the glibc 2.34 baseline (see
[Building a bundle](#building-a-bundle)) passed install tests with systemd as PID 1 on
Rocky Linux 9 (glibc 2.34, the RHEL 9 family), Debian 12 (2.36) and Ubuntu 24.04 (2.39), in
containers (`deploy/CLEAN_VM_RUNBOOK.md`); Ubuntu 22.04 (2.35) is not tested, and a test on a
real VM is still open. A bundle built on Ubuntu 24.04 without the baseline needs glibc 2.39.

## Install

1. **Copy** the `.tar.gz`, its `.sha256` file and the release public key to the host. Get the
   public key through a different channel than the archive (for example from the supplier's
   documentation or by phone-confirmed key id).
2. **Check the signature** with a `logicproof` binary you already trust, for example the one
   from the previous version or one you built from source. Unpack as root (or as the user
   who runs `sudo`) into a folder nobody else can write, not a shared `/tmp`:

   ```sh
   sha256sum -c logicproof-<version>-<target>.tar.gz.sha256
   tar -xzf logicproof-<version>-<target>.tar.gz
   # upgrade: the installed, trusted binary
   /opt/logicproof/current/bin/logicproof verify-bundle --pubkey release.pub logicproof-<version>-<target>
   # first install (no trusted binary yet): the bundled one
   ./logicproof-<version>-<target>/bin/logicproof verify-bundle --pubkey release.pub logicproof-<version>-<target>
   ```

   `verify-bundle` checks the signature, the hash and size of every file, the executable
   bits, and that no file was added or removed. Exit 0 means every check passed; exit 1
   means do not install. On a first install with no trusted binary, the bundled
   `bin/logicproof` can only show that the bundle is internally consistent; it cannot
   vouch for itself. Compare the `key id` line it prints with the key id you were given.
3. **Install** as root:

   ```sh
   cd logicproof-<version>-<target>
   sudo ./install.sh                     # or: --verify-with <trusted logicproof> --pubkey release.pub
   ```

   The installer refuses a bundle folder with files writable by others or owned by another
   user.

   The installer:
   - refuses a host whose glibc is older than the bundle needs (`VERSION`, `glibc_min=`);
   - checks every file against `SHA256SUMS` and refuses extra files or symbolic links; it
     reads `SHA256SUMS` once, checks the copy in `/opt` against that same list (and, with
     `--verify-with`, checks the copy's signature again) before activating it;
   - creates the system user `logicproof` (no login shell, no home folder);
   - copies the bundle to `/opt/logicproof/<version>/` and points `/opt/logicproof/current`
     at it;
   - writes `/etc/logicproof/server.json` and generates the server signing key
     `/etc/logicproof/keys/server.key` (mode 0600), but only if they do not exist yet;
   - installs `/etc/systemd/system/logicproof.service` (not started);
   - prints whether the analyzer sandbox is enforced on this kernel.

   Running it again with the same bundle changes nothing. It never overwrites a
   configuration, key, data folder or input share.

   Run as root, it never follows a symbolic link below the folders the service user owns
   or owned (M8 re-check N-06): it refuses (and changes nothing there) when
   `/etc/logicproof/keys`, a key file, `/var/lib/logicproof`, its `data` folder or
   `/srv/logicproof/inputs` is a symbolic link or has an unexpected owner. Inspect such a
   link before you remove it: it may be an attempt to make root change another file. Since
   this release `/var/lib/logicproof` and `/etc/logicproof/keys` belong to root; the service
   user owns only `data/` and the key file. Re-running `install.sh` converts an older install.

| Path | Owner, mode | Content |
|---|---|---|
| `/opt/logicproof/<version>/` | root, read-only | Program files of one version |
| `/opt/logicproof/current` | link | Active version |
| `/etc/logicproof/server.json` | root:logicproof 0640 | Configuration |
| `/etc/logicproof/keys/` | root:logicproof 0750 | `server.key` (logicproof 0600), `server.pub` (0644) |
| `/var/lib/logicproof/` | root:logicproof 0750 | Working folder of the service |
| `/var/lib/logicproof/data/` | logicproof 0700 | `state.json`, `state.seal`, `objects/`, `audit.log`, `audit.checkpoint`, `spool/` |
| `/srv/logicproof/inputs/` | root:logicproof 0750 | Input share: exported PLC projects, registers |

`./install.sh --prefix <dir> --no-systemd` installs below another folder, for a test install
without root (the fresh-install test uses this).

## First administrator

Create accounts while the server is **stopped**, as the service user, so the data folder
keeps its owner. The password is read from the first line of standard input. Do not put it
on the command line or in the shell history. The command prompts for it without echo
(`bash`: `read -s` is not available in `sh` on Debian and Ubuntu, where `sh` is `dash`):

```sh
sudo systemctl stop logicproof
sudo -u logicproof bash -c 'IFS= read -rsp "New password for admin: " PW && echo && printf "%s\n" "$PW" | \
  /opt/logicproof/current/bin/lp-server user-add --config /etc/logicproof/server.json \
  --username admin --display-name "Site admin" --admin'
sudo systemctl enable --now logicproof
curl -s http://127.0.0.1:8080/healthz          # {"status":"ok"}
```

Without `sudo` (a root shell), use `runuser -u logicproof -- bash -c '...'` with the same
command. The first start logs the sandbox state; check it as described in
[Sandbox status](#sandbox-status).

Each creation is written to the audit log (action `user-create`). Further users, project
membership and roles (author, safety approver, auditor) are then managed in the web app.
There an administrator can also disable and enable accounts, grant and remove the
administrator flag and reset passwords (never for their own account); every user changes
their own password on the **Password** page. Each change is in the audit log
(`user-update`) and ends the account's sessions. Ask people to change a password that an
administrator set: while one administrator set the passwords of both the author and the
approver of an analysis, the server refuses the approval (`four-eyes.same-admin`). It follows
the chain: an account whose password was set by an administrator account that another
administrator set up counts as set up by both.

With `two_admin_rule` (see [Configuration](#configuration)) an administrator flag granted in
the web app is only a request until a **second, already existing** administrator who is
independent of the first confirms it (the same "make administrator" action;
`user.admin-confirm-same` if one of them set up the other). Add the first two
administrators offline with `user-add --admin` as above, one command per person; each person
then changes their password in the web app.

## TLS reverse proxy

`lp-server` speaks plain HTTP and binds to `127.0.0.1:8080`. Do not change `bind` to a
non-loopback address without TLS in front. Put a TLS-terminating reverse proxy you already
operate (nginx, Apache httpd, HAProxy, IIS ARR, ...) in front of it:

- Terminate TLS with a certificate from your site PKI. Forward all paths (`/`, `/api/`,
  `/healthz`) to `http://127.0.0.1:8080`. Keep request bodies small; uploads are not used
  (analyses read from the input share).
- Set `"behind_tls": true` in `server.json` so session cookies carry `Secure`.
  `lp-server` refuses a non-loopback `bind` unless `behind_tls` is set.
- If the proxy runs on **another host**, set `bind` to the internal address and extend the
  unit's network allow-list with a drop-in. Otherwise `IPAddressAllow=localhost` blocks the
  proxy:

  ```ini
  # systemctl edit logicproof
  [Service]
  IPAddressAllow=192.0.2.10        # the proxy's address
  ```

- `lp-server` answers only to the host names in `allowed_hosts` (default: `localhost`,
  `127.0.0.1`, `::1` and the bind address; others get `421`). Proxies normally send the
  upstream address (`proxy_pass http://127.0.0.1:8080` in nginx, `ProxyPreserveHost Off` in
  Apache), which matches. If your proxy passes the original host on, list the name users
  type, for example `"allowed_hosts": ["logicproof.plant.example"]`.
- Limit login requests per client address at the proxy (for example nginx `limit_req` on
  `/api/v1/session`). `lp-server` bounds password hashing (64 waiting, 10 s) and answers
  `503 server.busy` beyond that, so a login flood from one address otherwise makes other
  people's logins wait or fail.
- Restrict who can reach the proxy (OT/IT network zoning) and log access there. LogicProof
  logs sign-ins and decisions in its own audit log.

## Single sign-on (OpenID Connect)

Optional (ADR-0011 option A, ADR-0041). Local accounts always keep working; single sign-on
adds "Sign in with <provider>" to the sign-in page. LogicProof is an OpenID Connect relying
party (authorization-code flow with PKCE S256). SAML-only identity providers need an OpenID
Connect broker of your choice in front of them. With `sso` configured, `lp-server` makes
outbound HTTPS requests, **only** to the identity provider's host (discovery, token and key
requests); nothing else changes about the network.

1. **Register LogicProof at your identity provider** as a confidential web client using the
   authorization-code flow. Redirect URI (exact): `https://<the name users type>/api/v1/sso/callback`
   (or `http://127.0.0.1:8080/api/v1/sso/callback` for a loopback-only test). Note the issuer
   URL, the client ID and the client secret.
2. **Store the client secret** in a file only the service user can read; it is never
   logged and never shown by LogicProof:

   ```sh
   sudo install -o logicproof -g logicproof -m 600 /dev/null /etc/logicproof/sso-client-secret
   sudo -u logicproof bash -c 'IFS= read -rsp "Client secret: " S && echo && printf "%s\n" "$S" > /etc/logicproof/sso-client-secret'
   ```

   `lp-server` refuses to start when the file is readable or writable by group or others.
3. **Add an `sso` section** to `server.json` and restart:

   ```json
   "sso": {
     "display_name": "Plant sign-in",
     "issuer": "https://idp.plant.example/realms/plant",
     "client_id": "logicproof",
     "client_secret_file": "/etc/logicproof/sso-client-secret",
     "redirect_uri": "https://logicproof.plant.example/api/v1/sso/callback"
   }
   ```

4. **Let the service reach the provider.** The unit allows only loopback addresses
   (`IPAddressAllow=localhost`). Add the provider's addresses with a drop-in; for a cloud
   provider whose addresses change, `IPAddressAllow=any` is the only setting that keeps
   working (lp-server itself still connects only to the configured host):

   ```ini
   # systemctl edit logicproof
   [Service]
   IPAddressAllow=198.51.100.20     # the identity provider's address(es)
   ```

   Name resolution uses the system resolver. Outbound proxies are not supported: the server
   needs a direct HTTPS connection to the provider.
5. **Accounts.** The identity is the provider's issuer and subject (`iss`, `sub`), never an
   e-mail address or a name. By default (`"provisioning": "admin-approval"`) a person whose
   identity is not linked gets the message that an administrator must approve them; the
   administrator sees the request on the **Users** page and creates the account from it
   (no password, no roles). People with an existing local account link it themselves on the
   **Password** page, their account page (one sign-in at the provider). Roles are always granted in LogicProof;
   group claims are not used. `"provisioning": "just-in-time"` creates an account without
   roles at the first sign-in instead. An administrator can remove a link on the Users page
   (it ends the person's single sign-on sessions).
6. **Approvals.** A person signed in with single sign-on confirms an approval by signing in
   again at the provider (`prompt=login`, `max_age=0`); the provider's `auth_time` must be
   after the request and at most 5 minutes old, and it serves one approval. Password
   sessions still confirm with the password. A provider that does not return `auth_time` or
   ignores `prompt=login` makes approvals by single sign-on users impossible
   (`sso.reauth-stale`); those users can be given a local password instead.
7. **Sign-out** ends the LogicProof session; if the provider publishes an
   `end_session_endpoint`, the browser continues there (RP-initiated logout).

| `sso` key | Default | Meaning |
|---|---|---|
| `display_name` | — | Shown as "Sign in with …" |
| `issuer` | — | Issuer URL (HTTPS). Must equal the `issuer` in the provider's discovery document exactly; LogicProof refuses a mismatch |
| `client_id` | — | Client ID at the provider |
| `client_secret_file` | — | File with the secret, mode `600` (omit with `client_auth: none`) |
| `client_auth` | `client_secret_basic` | `client_secret_basic`, `client_secret_post` or `none` (public client, PKCE only) |
| `redirect_uri` | — | Must end in `/api/v1/sso/callback`; HTTPS, or `http://` on loopback only |
| `endpoints` | (discovery) | Static `authorization_endpoint`, `token_endpoint`, optional `jwks_uri` and `end_session_endpoint`: skips discovery |
| `jwks_file` | (none) | Local JWK set file instead of fetching `jwks_uri` |
| `ca_file` | (system store) | PEM file with the CA certificates to trust for the provider **instead of** the system store |
| `algorithms` | `["RS256","PS256","ES256","EdDSA"]` | Accepted ID-token signature algorithms; `none` and `HS*` are always refused |
| `extra_hosts` | `[]` | Further `host:port` the provider's endpoints live on |
| `clock_skew_secs` | `60` | Allowed clock difference to the provider (at most 300) |
| `extra_scopes` | `["profile"]` | Scopes in addition to `openid` |
| `provisioning` | `admin-approval` | Or `just-in-time` (see step 5) |
| `post_logout_redirect_uri` | (none) | Sent with RP-initiated logout; register it at the provider |
| `timeout_secs` | `10` | Per request to the provider (1–60) |

The anonymous single sign-on routes are rate limited in each process (top-level `rate_limit`
section; defaults per client address 10 at once then 10 per minute, all addresses 300 at once
then 600 per minute; `429 sso.rate-limited` with `Retry-After`). Behind the TLS proxy, list
the proxy's address in `rate_limit.trusted_proxies` so that the client address from
`X-Forwarded-For` is counted, not the proxy's. Details: `docs/user-guide/single-sign-on.md`
(ADR-0056). A browser over the limit sees a short page (English or German) with the wait
time and a link back to sign-in; scripts get the JSON (ADR-0062).

**Start-up warnings about the proxy address** (ADR-0062). With `sso` configured, the server
writes one journal line at start-up when the setting is probably wrong; it starts anyway:

| Journal line starts with | Cause | Fix |
|---|---|---|
| `warning: rate_limit.trusted_proxies is empty although a reverse proxy is in front` | `behind_tls` is `true` (or `bind` is not loopback) and no proxy is listed: every sign-in counts for the proxy's address, so the whole site shares one per-address allowance (10 at once, 10 per minute) | Add the address the proxy connects from: `"rate_limit": {"trusted_proxies": ["127.0.0.1"]}` for nginx on the same host |
| `warning: rate_limit.trusted_proxies lists … that cannot connect to bind …` | A listed address can never be the connecting peer: a non-loopback proxy with a loopback `bind`, `127.0.0.1` with `bind` on a network address, an IPv4 address with `bind` `[::1]` | List the address the proxy really connects from |

Listing the proxy only helps when the proxy passes the client address on in
`X-Forwarded-For`. The tested nginx example below does **not** do that yet (it sets only
`Host`); with single sign-on, add to both `location` blocks:

```nginx
proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
```

nginx documents `$proxy_add_x_forwarded_for` as "the “X-Forwarded-For” client request header
field with the `$remote_addr` variable appended to it"
(https://nginx.org/en/docs/http/ngx_http_proxy_module.html, accessed 2026-12-18).
`lp-server` takes the right-most entry that is not a listed proxy, which is the address nginx
appended, so entries a client writes itself do not count. This line was **not** run through
`tls-proxy-test.sh` (UNVERIFIED end to end; the rule itself is covered by `lp-server` tests).

Check after a restart: `journalctl -u logicproof -b | grep 'warning: rate_limit'` prints
nothing when the setting fits. A loopback `bind` with `127.0.0.1` listed is the bundle's
set-up with nginx on the same host and gives no warning. Without `sso` the server uses no
client address and writes neither line.

The audit log records `sso.login`, `sso.link`, `sso.unlink`, `sso.reauth`, `sso.refused`
(with a short reason such as `aud` or `signature`; a sign-in refused before the provider
confirmed an identity, such as a cancelled sign-in, is written to the server log only),
`sso.request` and
`sso.request-dismiss`, each with the issuer and the SHA-256 of the subject; never a token,
an authorization code or the client secret.

**Provider notes.** Only facts from the vendors' own documentation that we read are given
here (accessed 2026-12-16); console steps are not reproduced.

- *Microsoft Entra ID*
  (https://learn.microsoft.com/en-us/entra/identity-platform/v2-protocols-oidc,
  https://learn.microsoft.com/en-us/entra/identity-platform/id-token-claims-reference):
  the endpoints live under the tenant authority `https://login.microsoftonline.com/{tenant}/v2.0`
  with discovery at `/.well-known/openid-configuration` below it; register a **Web** platform
  redirect URI. The documented example discovery document lists `client_secret_post` and
  `private_key_jwt` as token-endpoint authentication methods, so set
  `"client_auth": "client_secret_post"`. Set `issuer` to the `issuer` value of your tenant's
  discovery document. Entra's `sub` is pairwise per application, and the documentation names
  `sub` or `oid` (not e-mail or UPN) as the identifier to store; LogicProof stores `sub`. Group claims can be replaced by an overage reference to Microsoft Graph
  (a different host), one reason LogicProof does not map groups. **UNVERIFIED:** the ID-token
  claims reference does not list `auth_time`; whether Entra returns it for `max_age=0` was not
  checked against a tenant. Test an approval with a single sign-on user before relying on it.
- *Keycloak* (https://www.keycloak.org/securing-apps/oidc-layers): discovery at
  `/realms/{realm-name}/.well-known/openid-configuration`, so the issuer is
  `https://<keycloak host>/realms/{realm-name}`; endpoints under
  `/realms/{realm-name}/protocol/openid-connect/` (`auth`, `token`, `logout`). The client
  set-up steps in the Keycloak Server Administration Guide were not read for this release and
  are not reproduced.
- Other providers: any OpenID Connect provider with discovery (or static `endpoints`),
  the authorization-code flow, PKCE S256 and asymmetric ID-token signatures should work;
  none other was tested (**UNVERIFIED**).

## Configuration

`/etc/logicproof/server.json` (all keys: `services/api/README.md` in the source tree):

| Key | Default in the bundle | Note |
|---|---|---|
| `bind` | `127.0.0.1:8080` | Loopback only |
| `behind_tls` | `false` | Set `true` behind the TLS proxy |
| `data_dir` | `/var/lib/logicproof/data` | The only writable folder (unit `ReadWritePaths`) |
| `input_root` | `/srv/logicproof/inputs` | The only folder analyses may read |
| `signing_key` | `/etc/logicproof/keys/server.key` | Signs change records and audit checkpoints |
| `web_dist` | `/opt/logicproof/current/web` | |
| `analyzer.program` | `/opt/logicproof/current/bin/lp-analyzer` | Must match the server version |
| `analyzer.sandbox` | `required` | See [Sandbox status](#sandbox-status) |
| `analyzer.timeout_secs` | `1800` | Per analysis; the process is killed after it |
| `analyzer.memory_mib` | `8192` | Resident memory per analysis |
| `analyzer.max_parallel` | `2` | Further jobs are queued |
| `analyzer.job_lease_secs` | `120` | PostgreSQL store, several processes: a job of a process silent for this long is marked failed (`job.lease-expired`); keep at least twice `store.lock_timeout_secs` (ADR-0056) |
| `analyzer.max_output_mib` | `512` | Per output file, including the LAD/FBD drawings of a release pack (too large: `500 release.drawings`, analyzer code `render.too-large`, ADR-0053) |
| `analyzer.cache_mib` | `2048` | Result cache per project in `data_dir/cache/<project id>/`; `0` = off. Clear one with `logicproof cache clear --cache <that folder>` (ADR-0042, `docs/user-guide/result-cache.md`) |
| `analysis.max_counted_nodes` | (not set: `5000000`) | Graph size limit, 1000 to 100000000 (ADR-0059, ADR-0060). A project whose graph would be larger fails with `analysis.too-large` (web: "The project is too large for the analysis graph size limit …"). See [Graph size settings](#graph-size-settings) before raising it |
| `analysis.is_clone_budget` | (not set: `5000000`) | Budget of cloned ops in the instance-sensitive mode, 1000 to 100000000 (ANALYSIS_SPEC AN-04) |
| `allowed_hosts` | (not set) | Host names to answer to; see [TLS reverse proxy](#tls-reverse-proxy) |
| `audit_checkpoint_copy` | `null` (off) | A second folder for the signed audit checkpoint. It only helps where the service user can write new checkpoints but cannot put back an old one: another disk or share whose snapshots or retention the host owner controls (WORM, versioned share). Add it to the unit's `ReadWritePaths=` with a drop-in. Without it, use the journal head (see [Logs](#logs)). |
| `two_admin_rule` | `false` | `true`: an approval is refused when one administrator, directly or through administrator accounts they set up, created, set the password of or granted the roles of both the author's and the approver's account; granting the administrator flag needs a second administrator's confirmation. Recommended wherever two or more people administer the server (it is not switched on automatically). Without it, one administrator can still create an account, log in as it and change its password so that it counts as self-set; the audit log shows these steps. |
| `sso` | (not set: off) | Single sign-on with an OpenID Connect provider; see [Single sign-on](#single-sign-on-openid-connect) |
| `approver_may_disposition` | `false` | `false`: an approver who recorded, or last changed, the disposition of a blocking finding cannot approve that analysis (four-eyes per disposition, ADR-0034 Q-34-2). `true` allows it. The signed approval then names the policy `lp.four-eyes.approver-dispositions`. Set it only where a site has a single approver. |
| `clear_drafts_on_sign_out` | `false` | `true`: the web app deletes the unsent texts (justifications, reasons, comments) it keeps in the browser of this device when a person signs out. For shared workstations. Drafts never reach the server; a session that times out keeps them (ADR-0052). |

The unit limits the server and its analyses together to `MemoryMax=18G`
(`analyzer.memory_mib` × `analyzer.max_parallel` + 2 GiB). If you change those two keys,
change the limit with a drop-in (`systemctl edit logicproof`).

Restart after changes: `sudo systemctl restart logicproof`. Engineers copy exported projects
into the input share, for example `/srv/logicproof/inputs/<line>/<change>/old|new`. The
service user needs read access (group `logicproof`).

### Graph size settings

The `analysis` section is optional; without it the server uses the defaults, and the records
it signs are the same as those of a server without the section. Example:

```json
"analysis": { "max_counted_nodes": 8000000 }
```

- **When to raise `max_counted_nodes`.** Only when analyses fail with `analysis.too-large` and
  the host has the memory for larger graphs. The limit is a count of graph nodes, not memory:
  LogicProof's own SYNTHETIC test projects needed about 1.1 to 5 KiB per counted node
  (ADR-0059), so 8,000,000 nodes may need from about 9 GB to about 40 GB for one analysis.
  Raise `analyzer.memory_mib` and the unit's `MemoryMax=` with it, or the analysis is killed
  (`analysis.memory`) instead of refused. Memory per node on real projects is UNVERIFIED.
- **Range.** 1,000 to 100,000,000 for both keys; the server refuses to start with another
  value, and names the key. Below 1,000 even a small test project is refused (a typing
  error); above 100,000,000 (20 times the default) the memory needed is past any host this
  guide covers.
- **Server-wide.** Every project uses the same values; there is no per-project override yet.
- **Evidence.** A value other than the default is named in each analysis result (`limits`),
  the signed change record (binding schema `logicproof.record-binding/4`) and the `import`
  audit entry. `logicproof verify` re-runs with the recorded values.
- **Changing a value** makes approvals of analyses made before the change fail with
  `409 inputs.changed`: the approval re-runs the analysis and would sign other settings. The
  author creates a new analysis. Approvals already given stay valid.

## Sandbox status

Two layers confine the server and the analysis.

1. **systemd unit** (whole server): read-only file system except the data folder, no
   capabilities, `NoNewPrivileges`, private `/tmp` and `/dev`, only loopback addresses,
   a system-call filter. Check it with
   `systemd-analyze security logicproof.service`. The bundled unit scores 1.2 ("OK") with
   systemd 252 (Debian 12, Rocky Linux 9) and 255 (Ubuntu 24.04), checked on the running
   service. The unit lists the four system calls the analyzer needs for its own sandbox
   (`landlock_*`, `seccomp`) by name: systemd 252 does not know the `@sandbox` group, and
   without them the server refuses to start with the sandbox required. If you edit the
   unit, keep them, and check `journalctl -u logicproof` for lines such as
   `logicproof.service:67: Unknown system call group, ignoring`.
2. **lp-analyzer** (each analysis) confines itself before it reads any input:
   - Landlock: it can read only the job folder and write only its output folder, with no
     network (Landlock ABI 4, kernel 6.7 or later) and no signals or abstract sockets
     outside itself (ABI 6, kernel 6.12 or later);
   - seccomp allowlist: only the system calls an analysis was measured to need (reading,
     writing and renaming files in the job folder, memory, signals to itself); everything
     else, including sockets, `exec`, new processes, `mkdir` and `fallocate`, fails with
     `EPERM`. If a future kernel or C library makes the analyzer call something new, the
     analysis fails with an error in the journal instead of running unconfined;
   - resource limits: address space, file size, 64 open files, no new processes, no core
     dumps.

Check what this kernel enforces:

```sh
/opt/logicproof/current/bin/lp-analyzer sandbox-status        # exit 0: all layers enforced; 3: not
journalctl -u logicproof | grep 'analyzer sandbox'           # logged at every server start
```

With `"sandbox": "required"` (the default), `lp-server` refuses to start when a layer cannot
be enforced. Each analysis is also refused (`sandbox.unavailable`) if its analyzer reports a
gap. The analyzer's report of its sandbox state is checked for every job and stored with the
analysis and with each approval, next to the server's own start-up probe; it is shown in the
analysis API (`sandbox`) and written to the `import` and `approval` audit entries. The job's
report comes from the analyzer itself (self-attested); the probe shows what the kernel offers.

If the kernel lacks Landlock (for example, older enterprise kernels or Landlock not in the
`lsm=` boot list), you can set `"sandbox": "best-effort"`. The server then starts, applies
what it can and logs `analyzer sandbox DEGRADED` with the missing layers at start-up and for
each job. Treat this as a documented, accepted risk of your site. Prefer enabling Landlock
in the kernel.

## Logs

| What | Where |
|---|---|
| Server messages (start-up, sandbox status, job failures) | `journalctl -u logicproof` (stderr of `lp-server`) |
| Per-analysis messages | the same journal (an excerpt of the analyzer's stderr on failure); job folders under `data/spool/` are temporary |
| Audit log (sign-ins, projects, analyses, decisions, approvals, user changes) | `/var/lib/logicproof/data/audit.log`, hash-chained, append-only |

The audit log is part of the evidence. Do not rotate or truncate it. The server signs a
checkpoint of it (`data/audit.checkpoint`: sequence number and head hash) at start-up, every
100 entries, after every approval and at shutdown, and refuses to start when `audit.log` is
missing although the data folder has state, or is shorter than or differs from a checkpoint
(in the data folder or in `audit_checkpoint_copy`). `state.json` is sealed the same way
(`data/state.seal`); an edit outside the server stops the start too. Check the log at any
time:

```sh
sudo -u logicproof /opt/logicproof/current/bin/logicproof audit verify /var/lib/logicproof/data/audit.log \
    --checkpoint /var/lib/logicproof/data/audit.checkpoint --pubkey /etc/logicproof/keys/server.pub
```

`--anchor-from <CA-….approval.json>` also checks the log against the audit head that a
signed approval names, so an approval file kept outside the host shows a later cut. This
detects cuts and edits by anyone without the signing key; the host owner holds the key
(see [Keys](#keys)), which is why copies of checkpoints and approvals should leave the host.

**Journal head.** At every checkpoint the server writes the head to the journal:
`audit checkpoint: head seq <n> entry_hash <hash> (verify later with: logicproof audit verify
<audit.log> --expect-head <n>:<hash>)`. Someone who can write the data folder can put back a
complete older copy of it (state, seal, log and checkpoint together); the server then starts,
because the copy is consistent. The journal is outside the data folder, so check against the
last head it names, for example weekly or before an audit:

```sh
H=$(journalctl -u logicproof -o cat | grep -o 'head seq [0-9]* entry_hash [0-9a-f]*' | tail -1 | awk '{print $3":"$5}')
sudo -u logicproof /opt/logicproof/current/bin/logicproof audit verify /var/lib/logicproof/data/audit.log --expect-head "$H"
```

Forward the journal to your central log server if you have one; a copy there cannot be
rewritten from this host.

**Start-up rules.** The server also refuses to start when:

- `audit.checkpoint` is missing although the log has entries beyond genesis;
- `state.json` is missing although the log has entries beyond genesis or `state.seal`
  exists;
- `state.json` is the state *before* the last seal (put back one step);
- the log has entries after the head named in `state.seal` (for example after a crash
  between an audit entry and the state save, or a state put back from an older copy). The
  message lists the entries.

After checking the cause (`logicproof audit verify`, users and projects as expected), the
operator seals the current data folder with `lp-server reseal` (stopped server; see
[Upgrade](#upgrade) step 5); this is itself an audit entry. An incomplete **last line** of
the audit log (power loss or a full disk during a write) is repaired at start-up when no
checkpoint and no seal covers it: the bytes are kept in `audit.log.torn-<length>` next to the
log, the log is cut back to the last complete entry and a `restore` entry
(`what: audit-torn-tail`) records the cut. If a checkpoint or the seal covers those bytes,
the server refuses to start instead.

Journal retention follows your `journald.conf` (`SystemMaxUse=`, `MaxRetentionSec=`). The
journal is operational logging, not the evidence record.

## Backup and restore

Use the bundled tools in `/opt/logicproof/current/backup/` (procedure, checks and limits:
[`backup/README.md`](backup/README.md)). In short:

- `lp-backup.sh --dest <folder>` takes a **consistent backup while the server runs**: it
  copies `data/` (state, seal, audit log, checkpoint, objects) and `/etc/logicproof`
  (configuration and the private signing key), retries until the seal names the last copied
  audit entry, and writes the archive only after `logicproof audit verify` (chain, signed
  checkpoint, sealed head), an object check and a start check of `lp-server` on a scratch copy
  have passed. The last line names the audit head; keep it off the host.
- `logicproof-backup.service` + `logicproof-backup.timer` run it daily at about 02:17, which
  gives the default RPO of at most 24 hours (NFR-042) as long as each run succeeds; alert on
  a failed run.
- `lp-restore.sh --archive <file>` (service stopped, same LogicProof version installed) checks
  the archive and the backup the same way, moves the current data folder and keys aside, puts
  the backup in place with the right owners and modes, and verifies the audit log again. The
  restored folder keeps its seal, so `lp-server` starts with every check and no reseal. It
  warns when `audit_checkpoint_copy` holds a newer checkpoint (the restore cut the log; record
  it and move that file aside before starting).

The archive contains the private key and customer-derived results: encrypt it and keep
copies off the host. Test a restore at least once before relying on the backups.

Without the tools, a stopped server can be backed up by hand: `systemctl stop logicproof`;
`logicproof audit verify` on `audit.log`; `tar` of `/var/lib/logicproof/data` and
`/etc/logicproof`; `systemctl start logicproof`. Restore by hand: same version installed,
service stopped, extract over both folders, restore owners (`logicproof`) and modes
(`server.key` 0600), run `install.sh` again, `logicproof audit verify`, start.

## Keys

| Key | Where | Purpose | Handling |
|---|---|---|---|
| Server signing key | `/etc/logicproof/keys/server.key` (0600, service user) | Signs change records and audit checkpoints | Generated once by `install.sh`. Never copy it to clients. Back it up encrypted and offline. Losing it means new records get a new key id, while old records stay verifiable with the old `server.pub`. |
| Server public key | `server.pub`, also `GET /api/v1/keys/server.pem` | Lets anyone verify records offline | Give it to auditors with the records. Archive every public key ever used. |
| Release signing key | Not on the customer host | Signs the bundle manifest | Held by the supplier. Customers receive only the public key. Custody is decided in ADR-0063: one offline Ed25519 root key held by two custodians (media and passphrase split), two encrypted copies in two places, signing on an offline machine; the fingerprint comes with the pilot contract annex, this guide and a phone confirmation. Until the key ceremony, bundles carry the TEST key and are not for customers. |

`lp-server` refuses to start if `server.key` is readable by group or others. If the key may
be compromised, stop the server, keep the old `server.pub` for verifying past records, move
the old key away, generate a new one (`logicproof keygen --out
/etc/logicproof/keys/server`, then fix the owner and mode as above), restart, and record the
event in your change-management system.

## Upgrade

1. Back up (see above).
2. Verify the new bundle's signature with the **currently installed, trusted**
   `logicproof verify-bundle` and the release public key.
3. Run `sudo ./install.sh` from the new bundle. It installs `/opt/logicproof/<new>/`, then
   switches `current` atomically. It keeps the configuration, key and data, and refuses to
   activate an older version unless you pass `--allow-downgrade`.
4. `sudo systemctl restart logicproof`, then check `journalctl -u logicproof` for the sandbox
   line and `curl -s http://127.0.0.1:8080/healthz`.
5. From a build before the state seal (no `data/state.seal`), the server refuses to start
   once. Check the state (`logicproof audit verify` as above; users and projects as
   expected), then seal it while the server is stopped:
   `sudo -u logicproof /opt/logicproof/current/bin/lp-server reseal --config /etc/logicproof/server.json`.
   This is written to the audit log (`restore`, actor `lp-server.local-operator`). The same
   applies once to a data folder from an earlier M8 build whose log has entries after the
   sealed head (exports were not sealed then): the message lists them.
6. From a build without safety rule checks in the server (before ADR-0038), or whenever a
   new version brings another rule set: at the first start, every approved analysis made
   with another rule set (or none) goes back to In review. Its approval is withdrawn
   (`invalidation` audit entry by `lp-server`, `change: rule-set`, FR-054). The journal
   line `N approval(s) withdrawn: made with another safety rule set (FR-054)` gives the
   count. Such analyses
   cannot be approved again: start new analyses of those changes.

Old version folders stay in `/opt/logicproof/` for rollback. To roll back: stop the service,
run the older bundle's `install.sh --allow-downgrade` (or re-point `current` with `ln -sfn
<old> /opt/logicproof/current.new && mv -T /opt/logicproof/current.new
/opt/logicproof/current`), then start the service. Read the release notes first. A newer
server may have changed the data format, and then rolling back needs the backup.
Delete old version folders when you no longer need them.

## Uninstall

```sh
sudo ./uninstall.sh                                          # program and unit only
sudo ./uninstall.sh --purge --yes-delete-records-and-keys    # also config, keys, data, inputs, user
```

The default keeps `/etc/logicproof`, `/var/lib/logicproof` and `/srv/logicproof`. They hold
signed records, the audit log and the signing key. Archive them (see [Retention](#retention))
before you purge.

## Retention

Annex III, 1.2.1(f) of the Machinery Regulation (EU) 2023/1230 asks that the tracing log of
interventions and of safety-software versions uploaded after placing on the market be
"enabled for five years after such upload". The German version reads "bis zu fünf Jahre"
(up to five years), and a Commission guide chapter speaks of "at least five years". Which of
your records serve that purpose, and for how long you keep them, is your organisation's
decision. LogicProof's change records and audit log can be part of that evidence. Keeping
them does not by itself meet the requirement.

Practical notes:

- The installer never deletes the data folder, and `uninstall.sh` keeps it by default.
  LogicProof has no automatic deletion.
- Keep backups of `data/` and the public keys for at least as long as your retention policy
  requires. Plan media and format migration for that period.
- Records verify offline with `logicproof verify` and the archived `server.pub`, without a
  running server.

## SBOM and VEX

- `sbom/logicproof.cdx.json`, `sbom/lp-server.cdx.json`, `sbom/lp-analyzer.cdx.json`: CycloneDX
  1.5 from `cargo cyclonedx` (Rust dependencies of each binary, no build-only dependencies).
- `sbom/web.cdx.json`: CycloneDX 1.5 of the web app's production npm packages, built from
  `pnpm licenses list --prod` (name, version, licence, purl).
- `vex/logicproof.openvex.json`: OpenVEX v0.2.0. It is built offline at bundle time from
  `cargo deny check advisories` against the locally cached RustSec database, and it names
  that database's commit and date. It lists every advisory that affects a shipped Rust
  crate, every advisory the project chose to ignore in `deny.toml`, and every advisory in
  the recorded npm audit `docs/security/npm-audit.json` (as `pkg:npm` subcomponents), as
  `under_investigation`. A maintainer records the analysis in
  `docs/security/vex-assessments.json`: `not_affected` (with an OpenVEX justification and an
  impact statement), `affected` (with an action) or `fixed`, each with who and when. The
  script refuses an assessment that claims `not_affected` or `affected` without its reason.
  The tooling note names the npm audit's date and lockfile hash and says STALE if
  `pnpm-lock.yaml` changed since. An empty statement list means no matching advisory in that
  database snapshot and that recorded audit, not that no vulnerability exists.

Process (supplier side), on a connected development machine: refresh the advisory database
(`cargo deny fetch`), re-record the npm audit (`python3 -I deploy/bundle/npm-audit-record.py`,
which runs `pnpm audit --prod` and `pnpm audit`; the build itself stays offline), commit the
record, rebuild the bundle, review new statements, and publish the reviewed VEX with the
release. Audit results by date: `docs/security/DEPENDENCY_AUDIT.md`. Not covered:
vulnerabilities in the operating system, which are the host owner's responsibility.

## Building a bundle

From a source checkout on Linux (no network needed once dependencies are cached):

```sh
just bundle-build-image                     # once, needs Docker and network: Rocky Linux 9 + gcc
just bundle-el9 /secure/path/release.key   # arguments are positional
```

The key argument is an Ed25519 PKCS#8 PEM from `logicproof keygen`, mode 0600. Without it, the
manifest is signed with a throwaway **test** key generated in a temporary folder. Its public
key lands in `dist/TEST-KEY.pub` and the build warns. Such bundles are for testing only. Keys
are never written into the repository. `dist/` is git-ignored.

`bundle-el9` builds the three Rust binaries inside the `logicproof-build:el9` image (offline,
`--network none`; the source, cargo and rustup folders are mounted at their own paths), so
they link against its glibc 2.34 and run on RHEL 9, Debian 12 and Ubuntu 24.04; the build
fails if they need more (`--max-glibc 2.34`). The web app, SBOMs, VEX and signature are
made on the host as before. Plain `just bundle` (development and CI) builds on the host: the binaries need the build host's glibc
(Rust's standard library references `pidfd_spawnp@GLIBC_2.39` when built on glibc 2.39), and
`VERSION` says so (`glibc_min=`); `install.sh` refuses older hosts.

Reproducibility: `SOURCE_DATE_EPOCH` defaults to the last commit time. File order, owners,
modes and mtimes in the archive are normalised, gzip carries no timestamp, and build paths
are remapped. Checked on 2026-12-16 with one fixed key: two builds from empty `target/`
folders and a third from a second checkout under a different absolute path gave the same
archive SHA-256, and so did two `bundle-el9` builds from the two checkouts (a different archive
from the host build, as the binaries differ); no build path appears in any file. Same
machine, toolchain, lockfile, cargo and pnpm caches and RustSec database each time: builds
on different machines have not been compared, and a newer advisory database changes the VEX
file and with it the archive. The signature is deterministic (Ed25519), so the same key gives
the same `MANIFEST.dsse.json`; a test-key build differs every time.

Install tests: `just fresh-install-test` installs a bundle into a clean temporary root
without network and runs a full review journey (`deploy/bundle/fresh-install-test.sh`).
`just clean-vm-kit` and `just container-install-test <debian12|ubuntu2404|rocky9>` repeat the
install as an operator on a stock distribution image with systemd as PID 1, and
[`CLEAN_VM_RUNBOOK.md`](CLEAN_VM_RUNBOOK.md) describes the same on a real VM.

## Windows (manual steps)

No Windows bundle or installer is produced yet. The analyzer's Windows sandbox is built but
**has not been run on Windows by us**: a Job Object (one process, kill-on-close, memory and
CPU-time limits, UI restrictions), privileges removed and low integrity (no writes outside the
job folder). It has **no network or read confinement**, so `lp-analyzer sandbox-status`
always reports `network: unavailable` and is never "enforced"; the server only starts with
`"analyzer": { "sandbox": "best-effort" }`, and every analysis records that degraded state.
Check `lp-analyzer.exe sandbox-status --sandbox best-effort` on the target machine: every
other layer should say `enforced` or `partial`. ADR-0030 still excludes Windows servers from
pilots. If you still run it on Windows (evaluation only):

1. Build from source on Windows (`cargo build --release -p lp-cli -p lp-server -p
   lp-analyzer`, `pnpm --filter @logicproof/web build`). Copy the three `.exe` files,
   `apps/web/dist` and `locales/` to `C:\Program Files\LogicProof\<version>\`.
2. Create a local, non-administrator service account. Put data under
   `C:\ProgramData\LogicProof\data` and the key under `C:\ProgramData\LogicProof\keys`. Grant
   only that account and Administrators access with NTFS permissions (`icacls ...
   /inheritance:r`).
3. Generate the key (`logicproof.exe keygen --out C:\ProgramData\LogicProof\keys\server`).
   Write `server.json` like the Linux one with Windows paths, `bind` 127.0.0.1, and
   `sandbox` `best-effort`.
4. Add the administrator with `lp-server.exe user-add` (server stopped). Run
   `lp-server.exe serve --config ...` under the service account. `lp-server` is a console
   program, not a native Windows service, so start it with a service wrapper or a
   Task Scheduler "At startup" task of your choice (not tested by us).
5. Keep the Windows firewall closed for the port, and put a TLS reverse proxy in front as on
   Linux. Back up `C:\ProgramData\LogicProof` as described above.

## Wording

LogicProof output and this guide use "flags", "suggests" and "evidence". LogicProof does
not certify, guarantee or declare conformity. The responsible person at the manufacturer
decides and signs off.

## TLS reverse proxy: tested nginx example

[`proxy/nginx/logicproof.conf`](proxy/nginx/logicproof.conf) is a complete nginx server
configuration for the setup described in [TLS reverse proxy](#tls-reverse-proxy), with nginx
on the same host as `lp-server`. [`bundle/tls-proxy-test.sh`](bundle/tls-proxy-test.sh) runs
it unchanged apart from the host name and the certificate paths (ADR-0030 open condition 4).

**Why nginx.** The guide's examples already use nginx (`proxy_pass`, `limit_req`). nginx is a
package of the tested distribution (Ubuntu 24.04, `nginx` from the archive), and many sites
already run it. Caddy would also work, but its automatic certificate management is of no use on
an offline plant network. Apache httpd, HAProxy and IIS ARR can do the same things, but we
have not tested them. Distribution packages other than Ubuntu 24.04 (Debian 12; RHEL 9
AppStream) have **not been tested**.

**Settings the test used.**

- `server.json`: `"behind_tls": true` and
  `"allowed_hosts": ["<name users type>", "localhost", "127.0.0.1"]`. `bind` stays
  `127.0.0.1:8080`.
- The example passes on the name users type (`proxy_set_header Host $host`), so `lp-server`
  checks it against `allowed_hosts` as well. Keep `localhost` and `127.0.0.1` in the list for
  local health checks such as `curl http://127.0.0.1:8080/healthz`. Without that header line,
  nginx sends `127.0.0.1:8080`, which the defaults accept. The proxy's `server_name` is then
  the only name check.
- **HSTS.** `lp-server` sends no `Strict-Transport-Security` header, because it does not
  terminate TLS. The proxy adds `Strict-Transport-Security: max-age=31536000` on every
  response (`always`). There is no `includeSubDomains` and no `preload`: whether HSTS covers
  other names in your domain is a site decision.
- The other security headers come from `lp-server` and pass through the proxy unchanged:
  - `Content-Security-Policy`
  - `X-Content-Type-Options: nosniff`
  - `X-Frame-Options: DENY`
  - `Referrer-Policy: no-referrer`
  - `Cross-Origin-Opener-Policy` and `Cross-Origin-Resource-Policy: same-origin`
  - `Cache-Control: no-store` on `/api/`

  `server_tokens off` hides the nginx version.
- Port 80 answers only `301` to `https://` for the configured name. A catch-all server
  answers `421` on port 80. On port 443, a catch-all server refuses the TLS handshake for any
  other SNI name (`ssl_reject_handshake on`), and a request whose `Host` names another server
  gets `421`.
- The login rate limit allows 10 requests per minute per client address, with a burst of 10,
  on `/api/v1/session`, and answers `429` beyond that. It keys on the address nginx sees. Behind
  NAT or a second proxy, all clients share one bucket, so adjust the limit or the key.
  `lp-server`'s own lockout per account (`429 auth.locked`) applies as well.
- TLS 1.2 and 1.3 with nginx's defaults for ciphers, and no session tickets. Use a
  certificate from your site PKI. The test uses a throwaway self-signed P-256 certificate.
- Only IPv4 listeners (the test container has no IPv6) and HTTP/1.1. IPv6 and HTTP/2 were
  not tested.

**Running the test.** It needs Docker, the bundle, its public key and the clean-VM kit:

```sh
deploy/bundle/tls-proxy-test.sh dist/logicproof-<version>-<target>.tar.gz dist/TEST-KEY.pub \
    dist/logicproof-clean-vm-kit.tar.gz
```

`LP_BASE_IMAGE` replaces `docker.io/library/ubuntu:24.04`. On 2026-12-16 Docker Hub answered
`429 Too Many Requests`, so the run used `mirror.gcr.io/library/ubuntu:24.04`. The script
removes its container and image; `LP_KEEP=1` keeps them. It needs a host-built bundle for
glibc 2.39 or a `bundle-el9` bundle.

**Results 2026-12-16.**

- Environment: Ubuntu 24.04 container with systemd as PID 1; nginx/1.24.0 (Ubuntu); OpenSSL
  3.0.13; Docker 29.9.3 with cgroup v1.
- Bundle: `logicproof-0.1.0-x86_64-unknown-linux-gnu.tar.gz` (host build with the test key,
  SHA-256 `4cb4c1aecff095c3e151379d4f72eaf277bec3567f227c24fa5862f51af361aa`).
- Checks marked "from outside" were run from the Docker host. All others were run inside the
  container.

| Check | Result |
|---|---|
| listeners | PASS: `lp-server` on `127.0.0.1:8080` only; nginx on `:80` and `:443` |
| plain HTTP | PASS: `http://<container>:8080` from outside: connection refused (curl exit 7). Port 80: only `301` to `https://`, with no `lp-server` headers and no cookie |
| HTTPS | PASS: `/healthz` and the web app over HTTPS, verified against the test certificate (HTTP/1.1) |
| headers | PASS: HSTS from the proxy; CSP, nosniff, `DENY`, `no-referrer`, COOP and CORP from `lp-server`; API `no-store`; no nginx version |
| cookie | PASS: HTTPS login sets `__Host-lp_session=<token>; Path=/; HttpOnly; SameSite=Strict; Secure` |
| host checks | PASS: `Host: evil.example` through the proxy → `421`. SNI `evil.example` → handshake refused (curl exit 35). `Host: evil.example` directly at `lp-server` → `421 host.not-allowed`. The configured name → `200` |
| login limit | PASS: 25 rapid failed logins under distinct user names: 10 × `401`, then 15 × `429` from nginx (not `auth.locked`) |
| journey | PASS: `smoke.py --base https://logicproof.test`: project, analysis job, 2 dispositions, submit, approval with re-authentication, record and key download. Verdict counts: affected 1, not affected 1, unknown 0 |
| record | PASS: `logicproof verify` on the record downloaded through the proxy: all 25 checks that could be run passed (1 skipped) |

**Not covered.**

- This is a container, not a VM, and the proxy runs on the same host. A proxy on another host
  needs the `IPAddressAllow` drop-in above, which was not tested.
- No browser was used. The checks used curl and Python `urllib`, so a browser's handling of the
  `__Host-` cookie and of HSTS over this setup was not observed.
- Client certificates, OCSP and certificate rotation were not tested.

The smoke journey (`bundle/smoke.py`) now records a disposition for every finding before it
submits (ADR-0034). Before this change, it stopped at submit with `409 disposition.missing`.
This also affects `fresh-install-test.sh`, `container-install-test.sh` and `clean-vm-check.sh`,
which use the same script.
