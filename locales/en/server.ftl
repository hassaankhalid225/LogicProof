# lp-server operator commands — English (services/api, ADR-0048). The `serve` log lines stay
# English (journald, scripts and runbooks search them); so do the `verify-store: ok`, `NOTE` and
# `FAILED` result lines. Every key exists in every language (NFR-070; lp-i18n test).

server-help =
    USAGE:
        lp-server [--lang en|de] serve --config <file>
        lp-server [--lang en|de] user-add --config <file> --username <name> --display-name <text> [--admin]
        lp-server [--lang en|de] reseal --config <file>
        lp-server [--lang en|de] verify-store --config <file>
        lp-server [--lang en|de] store-import --config <file> --from <data folder>

    serve      Runs the server (loopback by default; see services/api/README.md).
    user-add   Adds a local account to the data folder; reads the password from the first line
               of standard input. Run it while the server is stopped. The creation is written to
               the audit log (action user-create, actor lp-server.local-operator).
    reseal     Seals the current state.json after you have checked it (an upgrade from a server
               without the state seal, or a restore). Run it while the server is stopped. Writes
               an audit entry (action restore, actor lp-server.local-operator). The server refuses
               to start when the state does not match its seal, the audit log is missing, or the
               log is shorter than its signed checkpoint (M8 review F-07).
    verify-store
               Checks the configured store after a restore (FR-084), with every server stopped:
               the audit chain, its signed checkpoints and the state seal (as at start-up), then
               every object the state refers to against its SHA-256. Exit 0 only when all pass.
    store-import
               Copies a file-store data folder (checked as at start-up) into the empty PostgreSQL
               database of the configuration (store.kind = postgres), verbatim: the same audit
               log and state, so checkpoints and approvals still verify, then appends the audit
               entries store-import and store-migration (one per database migration). Run it
               with every server stopped; see docs/user-guide/postgresql-store.md.

    The configuration is a JSON file: bind, data_dir, input_root, input_root_label, signing_key,
    web_dist, behind_tls, analyzer, audit_checkpoint_copy, store. The server makes no outbound network connection and sends no telemetry.

    LANGUAGE:
        Messages of these commands are in English or German: --lang en|de, else the variable
        LOGICPROOF_LANG, else the locale (LC_ALL, LC_MESSAGES, LANG), else English. The log lines
        of serve, the audit log and every stored or signed file do not depend on the language.
server-see-help = Run `lp-server --help` for the usage.
server-no-command = no command given
server-needs-value = { $option } needs a value
server-given-twice = { $option } given twice
server-unknown-argument = unknown argument { $argument }
server-unknown-command = unknown command { $command }
server-required = { $option } is required
server-lang-invalid = --lang "{ $value }": expected en or de
server-lang-env-invalid = { $variable }="{ $value }": expected en or de; set it to en or de, or unset it
server-password-read-failed = reading the password from standard input: { $error }
server-user-added = added { $username } as { $id }
server-store-verified = store { $kind }: audit log { $entries } entries, head seq { $seq } entry_hash { $entry_hash }; chain, checkpoints and state seal verified
server-state-sha256 = state sha256 { $sha256 }
server-objects =
    objects referenced by the state: { $objects }, { $problems ->
        [one] 1 problem
       *[other] { $problems } problems
    }
server-object-store = object store { $path }: { $objects } stored objects read and checked against their SHA-256
server-store-imported =
    imported { $entries } audit entries and the state (sha256 { $sha256 }); { $objects ->
        [one] 1 object
       *[other] { $objects } objects
    } copied; { $added ->
        [one] 1 audit entry
       *[other] { $added } audit entries
    } added (store-import, store-migration). Run `lp-server verify-store --config <file>` next.
server-sealed = sealed state.json (sha256 { $sha256 })

## Pages lp-server shows itself (ADR-0062)

# A person's browser that navigated to a single sign-on route over its rate limit
# (429 sso.rate-limited) gets this page instead of the problem JSON. API clients keep the JSON.

server-page-brand = LogicProof
server-page-rate-limited-title = Too many sign-in attempts
server-page-rate-limited-source = Too many single sign-on requests came from your network address in a short time.
server-page-rate-limited-global = This server received too many single sign-on requests in a short time.
server-page-rate-limited-retry =
    { $seconds ->
        [one] Try again in 1 second.
       *[other] Try again in { $seconds } seconds.
    }
server-page-back-to-sign-in = Back to sign-in
server-page-rate-limited-help = If this keeps happening, tell your administrator. Signing in with a local account and password is not affected by this limit.
server-page-error-code = Error code: { $code }
