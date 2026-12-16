# ADR-0033: Pre-pilot decisions (Windows `unsafe`, sandbox record, GuardLogix flags)

- **Status:** Accepted
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation of gate decisions (ADR-0021)
- **Related:** ADR-0028 (condition 2), ADR-0029 (analyzer boundary, decision 2), ADR-0030 (M8
  open conditions), `docs/security/M8_SECURITY_REVIEW.md` §10, `services/api/DESIGN_NOTES.md`
  API-15, `crates/lp-safety/DESIGN_NOTES.md` SB-13..SB-15, `docs/security/RELEASE_KEY_CUSTODY.md`

## Decisions

1. **`unsafe` in the Windows analyzer sandbox is accepted, confined.** The Job Object, privilege
   removal and low-integrity code needs `windows-sys` calls. It lives only in
   `crates/lp-analyzer/src/sandbox/windows.rs`, compiled only with `cfg(windows)`, behind a
   module-level `allow(unsafe_code)` with a reason; the crate root is `deny(unsafe_code)` and
   `main.rs` keeps `forbid(unsafe_code)`. Linux builds contain no `unsafe` of ours. This amends
   ADR-0029's "our crates keep forbid(unsafe_code)" for this one module.
   **Conditions:** a second reviewer reads every `unsafe` block (SECURE_DEVELOPMENT §6.1) and the
   code runs on a real Windows host before any Windows pilot. Until then the Windows sandbox is
   compiled and linted only, `required` mode refuses to start on Windows, and pilots stay
   Linux-only (ADR-0030).
2. **Sandbox state is kept per analysis in the audit log, not in signed records.** The
   analyzer's report is self-attested (F-17); putting it into the signed approval would give it
   the weight of a signature and break older verifiers. It is stored with each analysis, shown in
   the API, compared with the server's start-up probe (`matches_probe`), and written into the
   hash-chained `import` and `approval` audit entries with `attested_by: "lp-analyzer
   (self-attested)"`.
3. **GuardLogix class-isolation findings are flags only.** Rules CL-01..CL-10 in lp-safety flag
   standard↔safety accesses and alias problems with evidence; the vendor behaviour stays
   `UNVERIFIED` (L-45) and is never a verdict input (holdout2 F-2 stays `unknown`). Two gaps the
   work found are correctness issues, not flags, and are being fixed with an
   `ANALYSIS_VERSION` bump: register references naming an alias (empty slice) and writes through
   an alias with an undeclared base (dropped instead of widened). CL-03 becomes one summary
   finding per project. CL-02 and the older `boundary.standard-writes-f-io` both stay.
4. **Release key custody (D-09) remains the founder's decision.** The proposal recommends one
   offline file key with two custodians before pilots, an offline root with expiring signing
   keys before general availability; no key was generated.
5. **Bundles that leave our hands are built in the glibc 2.34 build image.** The clean-machine
   container test found that host-built binaries need glibc 2.39 and do not start on Debian 12
   (2.36) or RHEL 9 (2.34), and that systemd 252 drops the unit's `@sandbox` group (fixed by
   listing the syscalls). Any pilot or release bundle is built with
   `just bundle image=logicproof-build:el9` (`--max-glibc 2.34`, `VERSION` records `glibc_min`,
   `install.sh` refuses an older host before changing anything). Plain `just bundle` stays for
   local development and CI. The founder still runs `deploy/CLEAN_VM_RUNBOOK.md` on real VMs with
   stock kernels (Landlock layers there are expected to be fewer: UNVERIFIED).
