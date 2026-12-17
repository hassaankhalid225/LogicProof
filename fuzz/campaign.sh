#!/usr/bin/env bash
# Long fuzzing campaign (docs/security/FUZZING.md, SECURE_DEVELOPMENT FZ-1).
#
# Runs the named cargo-fuzz targets one after another, each for --secs seconds, under
# `nice -n 19` (the build machine is shared), seeds each corpus once from the repository's own
# SYNTHETIC / public test fixtures, and appends one line per run to a TSV log:
#
#   date_utc  target  seconds_requested  seconds_run  execs  corpus_files  corpus_bytes  result
#
# result is `clean` (libFuzzer exited 0 at max_total_time) or `FAIL(<exit>)`; crash inputs are
# kept in fuzz/artifacts/<target>/ by libFuzzer. Nothing is downloaded; no network is needed
# once the nightly toolchain and cargo-fuzz are installed.
#
# Usage: fuzz/campaign.sh [--secs 1800] [--log fuzz/campaign-log.tsv] target...
#        fuzz/campaign.sh --all            (every target in fuzz/Cargo.toml)
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/.." && pwd)"
secs=1800
log="$here/campaign-log.tsv"
targets=()
while [ $# -gt 0 ]; do
    case "$1" in
        --secs) secs="$2"; shift 2 ;;
        --log) log="$2"; shift 2 ;;
        --all) mapfile -t targets < <(sed -n 's/^name = "\(.*\)"$/\1/p' "$here/Cargo.toml" | grep -v '^lp-fuzz$'); shift ;;
        -h|--help) sed -n '2,16p' "$0"; exit 0 ;;
        *) targets+=("$1"); shift ;;
    esac
done
[ "${#targets[@]}" -gt 0 ] || { echo "campaign.sh: no target given (try --all)" >&2; exit 2; }
case "$secs" in ''|*[!0-9]*) echo "campaign.sh: --secs must be a whole number" >&2; exit 2 ;; esac

# Seed files for one target: fixture globs below the repository (never outside it).
seed_globs() {
    case "$1" in
        xml_reader) echo "crates/lp-simaticml/tests crates/lp-l5x/tests crates/lp-eval/corpus|*.xml *.L5X *.l5x" ;;
        simaticml_reader) echo "crates/lp-simaticml/tests crates/lp-eval/corpus crates/lp-eval/corpus-holdout2|*.xml" ;;
        l5x_reader) echo "crates/lp-l5x/tests crates/lp-eval/corpus crates/lp-eval/corpus-holdout2|*.L5X *.l5x" ;;
        st_parser|st_lower) echo "crates/lp-st/tests crates/lp-lower/tests crates/lp-eval/corpus|*.st *.scl" ;;
        sd_reader) echo "crates/lp-sd/tests crates/lp-eval/corpus crates/lp-eval/corpus-holdout2|*.s7dcl *.s7res" ;;
        canon_json) echo "tests/determinism crates/lp-canon|*.json" ;;
        *) echo "|" ;;
    esac
}

# Copy fixtures into the corpus, prefixed with selector bytes where the target reads one
# (st_parser/st_lower/sd_reader take the first byte as a mode selector).
seed() {
    local t="$1" dir="$here/corpus/$1" spec roots pats f n=0
    mkdir -p "$dir"
    spec="$(seed_globs "$t")"; roots="${spec%%|*}"; pats="${spec#*|}"
    case "$t" in
        oidc_*)
            n="$(python3 -I "$here/oidc-seeds.py" "$t" "$dir")"
            echo "seeded $t with $n generated synthetic file(s)"
            return 0 ;;
    esac
    [ -n "$roots" ] || return 0
    for r in $roots; do
        [ -d "$repo/$r" ] || continue
        for p in $pats; do
            while IFS= read -r -d '' f; do
                [ "$(stat -c %s "$f")" -le 262144 ] || continue
                local h; h="$(sha256sum "$f" | cut -c1-16)"
                case "$t" in
                    st_parser|st_lower)
                        for sel in 0 1; do printf "\\x0$sel" | cat - "$f" > "$dir/seed-$sel-$h"; done ;;
                    sd_reader)
                        case "$f" in
                            *.s7res) printf '\x01' | cat - "$f" > "$dir/seed-1-$h" ;;
                            *) printf '\x00' | cat - "$f" > "$dir/seed-0-$h" ;;
                        esac ;;
                    *) cp "$f" "$dir/seed-$h" ;;
                esac
                n=$((n + 1))
            done < <(find "$repo/$r" -type f -name "$p" -print0)
        done
    done
    echo "seeded $t with $n fixture file(s)"
}

cd "$here"
HOST="$(rustc +nightly -vV | sed -n 's/^host: //p')"
echo "building fuzz targets (nightly, nice 19)..."
nice -n 19 cargo +nightly fuzz build --target "$HOST"

[ -f "$log" ] || printf 'date_utc\ttarget\tseconds_requested\tseconds_run\texecs\tcorpus_files\tcorpus_bytes\tresult\n' > "$log"
status=0
for t in "${targets[@]}"; do
    seed "$t"
    out="$here/target/campaign-$t.log"
    mkdir -p "$here/target"
    start=$(date +%s)
    set +e
    nice -n 19 cargo +nightly fuzz run --target "$HOST" "$t" "corpus/$t" -- \
        -max_total_time="$secs" -print_final_stats=1 -rss_limit_mb=2048 > "$out" 2>&1
    rc=$?
    set -e
    end=$(date +%s)
    execs="$(sed -n 's/^stat::number_of_executed_units: *//p' "$out" | tail -1)"
    files="$(find "corpus/$t" -type f | wc -l)"
    bytes="$(du -sb "corpus/$t" | cut -f1)"
    result=clean
    [ "$rc" -eq 0 ] || { result="FAIL($rc)"; status=1; }
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$t" "$secs" \
        "$((end - start))" "${execs:-?}" "$files" "$bytes" "$result" >> "$log"
    echo "$t: $result, ${execs:-?} execs in $((end - start)) s, corpus $files files (log $out)"
done
exit "$status"
