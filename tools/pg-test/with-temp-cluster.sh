#!/usr/bin/env bash
# Runs a command against a throwaway PostgreSQL cluster (ADR-0044, `just test-pg`).
#
# initdb in a fresh temporary folder, listens on 127.0.0.1 and a random high port only, trust
# authentication (nobody else can reach it during the run), fsync off (test data only).
# The cluster is stopped and its folder removed when the command ends, also on failure or
# Ctrl-C. Exports LP_TEST_PG_URL (superuser) for the command; the tests create one database per
# test and a login role `lp_test_app` without privileges of its own.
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

as_pg() {
    # initdb refuses to run as root: run the server as the `postgres` system user then.
    if [ "$(id -u)" = 0 ]; then
        runuser -u postgres -- "$@"
    else
        "$@"
    fi
}

cleanup() {
    as_pg "${PGBIN}/pg_ctl" -D "${tmp}/data" -m immediate -w stop >/dev/null 2>&1 || true
    rm -rf "${tmp}"
}
trap cleanup EXIT INT TERM

if [ "$(id -u)" = 0 ]; then
    chown postgres "${tmp}"
fi
as_pg "${PGBIN}/initdb" -D "${tmp}/data" -U postgres -A trust -E UTF8 --locale=C --no-sync >/dev/null
as_pg "${PGBIN}/pg_ctl" -D "${tmp}/data" -l "${tmp}/server.log" -w \
    -o "-c listen_addresses=127.0.0.1 -p ${port} -k ${tmp} -c fsync=off -c max_connections=200" \
    start >/dev/null
echo "with-temp-cluster: $("${PGBIN}/postgres" --version) on 127.0.0.1:${port} (${tmp})" >&2

export LP_TEST_PG_URL="postgres://postgres@127.0.0.1:${port}/postgres"
set +e
"$@"
status=$?
set -e
exit "${status}"
