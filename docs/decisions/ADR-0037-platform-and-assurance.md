# ADR-0037: Platform and assurance (supply-chain gates, cross-OS determinism, aarch64, fuzzing hours, backup/restore)

- **Status:** Proposed (platform and assurance agent, 2026-12-16; lead to accept)
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation of gate decisions (ADR-0021)
- **Related:** ADR-0014 (CI and quality gates), ADR-0030 (M8 gate, conditions 2 and 4),
  ADR-0033, PRD FR-042, FR-084, NFR-010, NFR-042, `docs/security/SECURE_DEVELOPMENT.md` §13
  (SH-2) and §14, `docs/security/DEPENDENCY_AUDIT.md`, `docs/security/M8_SECURITY_REVIEW.md`
  §10, `docs/security/AARCH64.md`, `docs/security/FUZZING.md`, `deploy/backup/README.md`

## Context

STATUS "Next steps" and ADR-0030 left these open: `pnpm audit` not in CI (condition 4), no
secret scan in CI (SH-2), no end-to-end 100-run determinism check on Linux and Windows
(FR-042; only canonical-hash vectors), aarch64 seccomp checked by an interpreter test only
(condition 2), fuzzing below the 0.5 h per parser target for most targets, and backup/restore
(FR-084, NFR-042) documented as a manual stop-copy-start procedure without a verified restore.

## Decisions

1. **npm advisories are a CI gate with expiring, reviewed waivers.**
   `tools/supply-chain/npm-audit-gate.py` (`just npm-audit`) runs `pnpm audit --prod` and
   `pnpm audit`, reusing the summary code of `deploy/bundle/npm-audit-record.py`. It fails at
   severity **moderate or higher for shipped runtime packages** (`--prod`) and **high or higher
   for everything** (SECURE_DEVELOPMENT §14 asks for `--audit-level high`; the runtime set is
   stricter because it ships to customers). An unknown severity counts as the worst. The only
   waiver is a reviewed assessment in `docs/security/vex-assessments.json` (the file
   `make-vex.py` already turns into OpenVEX), validated by `make-vex.py`'s own rules (no
   `not_affected` without an OpenVEX justification and an impact statement, no `affected`
   without an action), with status `not_affected` or `affected` **and an `expires` date that has
   not passed**. One file serves the bundle's VEX and the CI gate, so a waiver is always
   visible in the shipped VEX. CI keeps the audit record as an artifact.
2. **Secret scan: gitleaks 8.30.1, pinned by SHA-256, without gitleaks-action.**
   gitleaks is MIT-licensed; gitleaks-action needs a licence key for organisation accounts
   (gitleaks README at v8.30.1). `tools/secret-scan/gitleaks.sh install` downloads the release
   archive and refuses it unless its SHA-256 equals the pinned value (copied from the release's
   checksums file and checked on 2026-12-16). `just secrets` scans the full git history and the
   uncommitted changes; `just secrets-staged` (about 0.1 s) is part of `just precommit`; CI scans
   the full history (`fetch-depth: 0`). `.gitleaks.toml` extends the default rules; its two
   allowlist entries are narrow (one rule and one exact pattern each) and cover the three
   false positives in the history (PEM labels in Rust code and doc comments; an IR_SPEC table).
   A planted Ed25519 PEM key is still found (checked).
3. **Scheduled checks** (`.github/workflows/scheduled.yml`): daily RustSec advisories with a
   fresh database (cargo-deny), the npm gate and the history secret scan, so a new advisory
   against unchanged lockfiles shows without a push. **Long fuzzing runs weekly** (and on
   demand), 30 minutes per target as parallel jobs. This departs from ADR-0014 ("nightly"):
   12 targets × 30 min = 6 runner hours per run, which a private repository pays for. The lead
   may switch the cron to daily.
4. **FR-042 end to end.** `tools/determinism/analysis-hashes.py` runs the CLI over 12
   SYNTHETIC projects from the repository (lp-safety press, lp-eval corpus and holdout2, lp-l5x
   fixtures): `ir`, `safety boundary`, `safety check`, `diff`, `impact --revalidation` and a
   signed `record` (63 commands), with the "new" version made by one fixed textual edit. Each
   run copies the inputs in a shuffled file-creation order and varies `RAYON_NUM_THREADS`; every
   output hash must equal run 0. `just determinism-100` is the FR-042 acceptance run. CI runs it
   on Linux x86-64, Windows x86-64 and Linux arm64 and a follow-up job compares the three hash
   tables. **No golden hash file is committed**: analysis output changes legitimately with
   `ANALYSIS_VERSION`, and a golden file would conflict with every analysis change; the
   cross-OS comparison within one CI run is what FR-042 asks for. The record is signed with a
   key derived at run time from a fixed public seed (never a committed key file).
5. **aarch64.** Real-kernel evidence comes from GitHub-hosted `ubuntu-24.04-arm` runners: the
   `rust` matrix (clippy and all tests), an `aarch64-sandbox` job that **fails unless
   `lp-analyzer sandbox-status` reports every layer enforced** and then runs the analyzer,
   spool and server tests in `required` mode, the `bundle` matrix (fresh-install and
   backup/restore tests) and the determinism matrix. Local qemu-user runs (`just
   aarch64-test`) are recorded as **limited evidence** only: qemu-user returns `ENOSYS` for
   seccomp and Landlock and silently ignores memory rlimits (`docs/security/AARCH64.md`).
   aarch64 bundles are built on an aarch64 host (`just bundle-el9` should work unchanged
   there because the Rocky 9 image is multi-arch; not run, UNVERIFIED); cross-building bundles
   is not supported.
6. **Backup/restore without stopping the server and without server changes.**
   `deploy/backup/lp-backup.sh` copies checkpoint, seal, state, then log and objects, and
   retries until the copy satisfies lp-server's own start-up rules (seal names the last copied
   log entry and the copied state; checkpoint within the log). If the copy caught the moment
   between seal and state rename, it performs the server's roll-forward in the copy. Before an
   archive is written: object hashes and references, `logicproof audit verify` (chain, signed
   checkpoint, `--expect-head` of the sealed head) and a **start check** (lp-server on a scratch
   copy, loopback port 0, no checkpoint copy folder so the real one is never written, sandbox
   best-effort since no analysis runs). `lp-restore.sh` repeats every check, moves what it
   replaces aside, and restores keys and data with owners and modes; the restored folder keeps
   its seal, so no `reseal` and no weakening of the start-up rules. A daily systemd timer
   gives the NFR-042 default RPO (≤ 24 h) as long as each run succeeds.
   `deploy/backup/backup-restore-test.sh` (CI, both architectures) backs up during about
   1,000 concurrent audited writes and restores onto a second install root with its own key.
7. **Fuzzing hours** are run with `just fuzz-campaign` (`fuzz/campaign.sh`: one target at a
   time, `nice 19`, corpus seeded from the repository's fixtures, one TSV line per run) and
   recorded in `docs/security/FUZZING.md`. The SSO relying party (`lp-oidc`, ADR-0041) parses
   network input with its own code, so it gets four targets (lead addition): `oidc_http_response`
   (HTTP/1.1 head, Content-Length and chunked bodies), `oidc_jws` (compact JWS, header JSON,
   algorithm allow-list, ID-token claim check), `oidc_jwks` (JWK set, then ring signature check
   with each key) and `oidc_discovery` (response, JSON, every endpoint through the `Url` parser;
   `OidcClient::discover` itself is private and async, so the target repeats its parsing steps
   through the public API). Their seeds are generated at run time by `fuzz/oidc-seeds.py`
   (JWT-shaped seeds would trip the secret scan if committed).

8. **Schema tests cannot pass by skipping in CI** (lead addition). The lp-pack tests that check
   pack elements and the SBOM against JSON Schemas need Python `jsonschema` and `referencing`
   and skip without them. The Linux Rust CI jobs install both from hash-pinned wheels
   (`tools/ci/requirements-jsonschema.txt`, `pip --require-hashes --only-binary :all:`) into a
   venv and set `LP_REQUIRE_JSONSCHEMA=1`, which turns the skip into a failure. Windows keeps the
   skip (UNVERIFIED whether its image has `python3`).

## Consequences

- CI gets four more jobs per push (npm gate, secrets, cross-OS comparison, aarch64 sandbox)
  and arm64 entries in three matrices; arm64 minutes are billed for a private repository.
- A new npm advisory at the thresholds blocks merges until it is fixed or assessed with an
  expiry. Waivers expire and must be renewed by a person.
- Developers need `just secrets-install` once (`just setup` does it); without it
  `just precommit` stops with an install hint.
- `just ci` now also runs `determinism-e2e` (2 runs; needs a release build of `lp-cli`), the
  secret scan and the Python tool tests.
- The backup archive contains the private signing key; operators must encrypt it and move it
  off the host (stated in the scripts, the unit and the README).

## Open points

- None of the new CI jobs has run on GitHub yet (this session does not push). In particular
  UNVERIFIED: Landlock on the `ubuntu-24.04-arm` runner kernel, `python` on the Windows runner
  image, `taiki-e/install-action` on arm64. ADR-0030 condition 2 (aarch64 part) closes only
  after the `aarch64-sandbox` job has passed once.
- The npm thresholds (moderate for runtime, high for all) are this ADR's choice; the lead may
  change them.
- A check-only subcommand in lp-server (`lp-server check --config`) would replace the
  start-and-stop check; it belongs to the services/api owners.

## Sources (accessed 2026-12-16)

- gitleaks v8.30.1: <https://github.com/gitleaks/gitleaks> (LICENSE: MIT; README: organisation
  accounts need `GITLEAKS_LICENSE` for gitleaks-action);
  <https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_checksums.txt>.
- GitHub-hosted runners (arm64 labels for public and private repositories):
  <https://docs.github.com/en/actions/reference/runners/github-hosted-runners>.
- QEMU linux-user system-call handling: `linux-user/syscall.c` at v8.2.2 and v11.2.0
  (<https://github.com/qemu/qemu>), see `docs/security/AARCH64.md`.
- Rocky Linux 9 image platforms: `https://quay.io/v2/rockylinux/rockylinux/manifests/9` (OCI
  index lists linux/amd64 and linux/arm64).
- cargo-deny-action inputs (`command`, `command-arguments`):
  `action.yml` at commit `bb119f768ea239e765aeaef5769558d4f21213aa`.
