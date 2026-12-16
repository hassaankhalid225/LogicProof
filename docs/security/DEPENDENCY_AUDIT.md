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
vulnerabilities found" when it finds nothing. CI does not run it yet. Adding it to the CI gate
(SECURE_DEVELOPMENT §14, `--audit-level high`) is left to whoever owns `.github/`.

Machine-readable npm record: `docs/security/npm-audit.json`. VEX consequence: the bundle's
OpenVEX file has no statements from these sources until a new advisory appears. Its tooling note
names both snapshots.

Not covered: the `fuzz/` workspace (own lockfile, nightly, never shipped); the Windows
TIA export agent (not built until L-02; `dotnet package list --vulnerable` is planned in
SECURE_DEVELOPMENT §14);
operating-system packages on the customer host (the host owner's responsibility, deploy/README
"SBOM and VEX").
