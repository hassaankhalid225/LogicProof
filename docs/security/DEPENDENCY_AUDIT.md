# Dependency advisory audits

Dated record of the advisory checks for LogicProof's third-party dependencies (VULNERABILITY_HANDLING
§5 "CI advisory gates", §7 VX-1). Newest first. Each entry says what was checked, with which tool
and database, and what it found. "0 advisories" means no advisory in that database matched the
locked dependency versions at that time. It does not mean that the dependencies have no
vulnerabilities.

How the results reach the release bundle:
- Rust: `deploy/bundle/build-bundle.sh` runs `cargo deny --offline check advisories` against the
  cached RustSec database. `deploy/bundle/make-vex.py` turns each match into an OpenVEX statement
  and names the database commit and date.
- npm: no offline advisory database exists for the bundle build. A maintainer runs
  `python3 -I deploy/bundle/npm-audit-record.py` on a connected development machine. It runs
  `pnpm audit --prod` and `pnpm audit` against the npm registry, sending the public package
  names and versions from `pnpm-lock.yaml` and no customer data. Commit the resulting
  `docs/security/npm-audit.json`. `make-vex.py` reads it by default, adds a statement for each
  advisory (`pkg:npm/...`), and marks the record STALE in the VEX tooling note if
  `pnpm-lock.yaml` has changed since.
- Assessments: `docs/security/vex-assessments.json` (create it when the first advisory needs
  one). Entries look like
  `{"assessments": [{"vulnerability", "status", "justification", "impact_statement", "action_statement", "assessed_by", "date", "notes"}]}`.
  `make-vex.py` refuses `not_affected` without an OpenVEX justification and an impact
  statement, and refuses `affected` without an action statement. An advisory without an
  assessment stays `under_investigation`.

## CI gate and waivers (ADR-0037)

- Every push and pull request: `cargo deny check` (advisories, licences, bans, sources) and
  `just npm-audit` (`tools/supply-chain/npm-audit-gate.py`): `pnpm audit --prod` fails at
  severity moderate or higher, the full `pnpm audit` at high or higher. CI keeps the audit
  record (`target/npm-audit-record.json`, same schema as `npm-audit.json`) as an artifact.
- Daily (`.github/workflows/scheduled.yml`): the same checks with a fresh RustSec database, so
  a new advisory against unchanged lockfiles fails a scheduled run without a push.
- **Waivers** live in `docs/security/vex-assessments.json`, the same file `make-vex.py` turns
  into the bundle's OpenVEX statements. An advisory at or above the threshold passes the gate
  only with an assessment that passes `make-vex.py`'s validation, has status `not_affected` or
  `affected`, and has an `expires` date (`YYYY-MM-DD`, UTC) that has not passed. Example:

  ```json
  {"assessments": [{"vulnerability": "GHSA-xxxx-xxxx-xxxx", "status": "not_affected",
    "justification": "vulnerable_code_not_in_execute_path",
    "impact_statement": "Only the CLI of the package is affected; the web app imports its parser.",
    "assessed_by": "<person id>", "date": "2026-12-16", "expires": "2027-01-31"}]}
  ```

  A `fixed` or `under_investigation` assessment, a waiver without `expires`, or an expired one
  does not waive anything. Rust advisories are waived only through `deny.toml` `ignore`
  entries with a reason (cargo-deny's own mechanism, reviewed in the pull request); add a
  matching assessment so the VEX carries the justification.

## 2026-12-16 (ADR-0037, 13:27 UTC)

Repository state: branch `claude/admiring-allen-rf1fdz` at `6bd878f` plus the ADR-0037 work. No
dependency versions changed. `pnpm-lock.yaml` sha256 unchanged
(`16f50ea1f99672514617df4d13d027a8f41e0d8f45f1a0b56859b23200536582`), so
`docs/security/npm-audit.json` stays current.

| Check | Tool | Database / source | Result |
|---|---|---|---|
| `just npm-audit` (gate: `pnpm audit --prod` at >= moderate, `pnpm audit` at >= high) | pnpm 10.28.0 via `npm-audit-gate.py` | npm registry audit endpoint, run 2026-12-16 ~12:50 UTC | **passed**: 0 advisories over 11 runtime packages and over 159 packages |
| `cargo deny check advisories` | cargo-deny 0.22.3 | RustSec advisory-db fetched 2026-12-16 13:27 UTC; commit `6ec1da012ca7d3ca50dbd106194d42cbf6d84f3b` (unchanged since the entry below) | **advisories ok** |
| `just secrets` (history + uncommitted) | gitleaks 8.30.1 (pinned SHA-256) with `.gitleaks.toml` | 300 commits | **no leaks** after the two narrow allowlist entries; before them 3 findings, all false positives (PEM label strings in `crates/lp-evidence/src/keys.rs` and `crates/lp-cli/tests/evidence_cli.rs`, `pointer/ANY/VARIANT` in `docs/architecture/IR_SPEC.md`) |

## 2026-12-16

Repository state: branch `claude/admiring-allen-rf1fdz` at `7fcdb2f` plus this hardening work. No
dependency versions changed, except that `rustix` 1.1.6 (already locked) became a direct
dependency of `lp-intake` and `lp-analyzer`, and `windows-sys` 0.61.2 (already locked) a
Windows-only dependency of `lp-analyzer`. Lockfiles `Cargo.lock` and `pnpm-lock.yaml`
(sha256 `16f50ea1f99672514617df4d13d027a8f41e0d8f45f1a0b56859b23200536582`).

| Check | Tool | Database / source | Result |
|---|---|---|---|
| `pnpm audit --prod` (web app runtime packages) | pnpm 10.28.0 | npm registry audit endpoint via `https://registry.npmjs.org/`, run 2026-12-16 ~11:00 UTC, re-recorded 11:05:56 UTC | **0 advisories** over 11 packages (info 0, low 0, moderate 0, high 0, critical 0) |
| `pnpm audit` (all, incl. dev/build tooling) | pnpm 10.28.0 | same | **0 advisories** over 159 packages |
| `cargo deny check advisories` (Rust workspace, all features, targets x86_64/aarch64 Linux and x86_64 Windows per `deny.toml`) | cargo-deny 0.22.3 | RustSec advisory-db fetched 2026-12-16 11:03 UTC; commit `6ec1da012ca7d3ca50dbd106194d42cbf6d84f3b`, committed 2026-12-16T11:38:03+01:00 | **advisories ok**: 0 errors, 0 warnings, 0 notes. `deny.toml` ignores no advisories. |

SECURE_DEVELOPMENT §10 marks the pnpm audit command as `UNVERIFIED`. It is now verified: pnpm
10.28.0 has `pnpm audit [--prod] [--json]`, and it exits with 0 and prints "No known
vulnerabilities found" when it finds nothing. CI did not run it yet at that time; since ADR-0037 it is a CI gate (section "CI gate and
waivers" above).

Machine-readable npm record: `docs/security/npm-audit.json`. VEX consequence: the bundle's
OpenVEX file has no statements from these sources until a new advisory appears. Its tooling note
names both snapshots.

Not covered: the `fuzz/` workspace (own lockfile, nightly, never shipped); the Windows
TIA export agent (not built until L-02; `dotnet package list --vulnerable` is planned in
SECURE_DEVELOPMENT §14);
operating-system packages on the customer host (the host owner's responsibility, deploy/README
"SBOM and VEX").
