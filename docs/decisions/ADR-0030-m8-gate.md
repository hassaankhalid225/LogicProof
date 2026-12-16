# ADR-0030: M8 gate (pilot-ready release)

- **Status:** Accepted, with open conditions
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation of gate decisions (ADR-0021)
- **Related:** master prompt §8 (M8: "Security review with no critical findings; fresh install
  < 30 min on a clean machine"), ADR-0006, ADR-0029 (analyzer process boundary), ADR-0031 and
  ADR-0032 (security fixes), `docs/security/M8_SECURITY_REVIEW.md` (§3 findings, §7 fix status,
  §8 re-check, §9 fixes after re-check), `deploy/README.md`, `crates/lp-eval/RESULTS_HOLDOUT2.md`

## Evidence

| Criterion | Result |
|---|---|
| Installer, docs, hardening | Signed, reproducible offline bundle (`just bundle`, DSSE manifest, CycloneDX SBOMs, OpenVEX skeleton); `logicproof verify-bundle`; idempotent `install.sh`/`uninstall.sh` that refuse a tampered bundle, foreign-writable bundles and symbolic links or unexpected owners under service-user paths; hardened systemd unit (`systemd-analyze security` exposure 1.2 OK); operator guide `deploy/README.md` (incl. the one-time `lp-server reseal` upgrade step). |
| Analyzer isolation | One `lp-analyzer` child process per job (lp-spool protocol, lp-server links no parser). Linux sandbox: rlimits, no-new-privs, Landlock fs/net/scope, seccomp **allowlist** (default EPERM; foreign architecture killed). Allowlist measured under strace with 0 EPERM over 2,965 eval runs and 65 public samples (fix agent). |
| **Security review, no critical findings** | First independent review: 0 Critical, 1 High (F-01, sandbox escape via chmod/prlimit), 6 Medium, 7 Low, 5 Info. All fixed or documented (ADR-0031). Second, new independent reviewer re-checked the fixes: **0 Critical, 0 High open**; 5 new Medium (N-02..N-06), 1 Low (N-01), 3 Info. Those were fixed or documented (ADR-0032). **Lead reproduced** F-01 before the fix (chmod 0600→0644 outside the sandbox; parent's limits lowered, parent crashed) and after both fix rounds (chmod, readlink, prlimit, setpriority, shmget → EPERM; file stays 0600; parent limits unchanged), and N-01 after the fix (`file_getattr`/`file_setattr` → EPERM as root; flags unchanged; audit log still appendable). |
| **Fresh install < 30 min** | `just fresh-install-test` on the final code: **1.1 s** wall time from verify-bundle to uninstall: install (twice, idempotent), user setup, server start with every sandbox layer enforced, analysis job, four-eyes approval, `logicproof verify` of the record (24/24 runnable checks) and `audit verify`, installer symlink test PASSED. **Caveat:** same container, empty prefix, `env -i`, loopback-only network namespace; not a different distribution, not systemd as PID 1, not a customer VM. |
| Analysis quality (carried into the release) | Second independent hold-out (new evaluator, 652 mutations): after fixes, Q-06 recall 100 % on open, holdout and holdout2; Q-07 0.0 % on all three; unexpected unknown 6.1 % on holdout2 (target ≤ 5 %; conservative direction). `ANALYSIS_VERSION` `lp-analysis/2`. |
| Quality gates (lead, final merge) | `just ci`: 737 Rust tests (+10 ignored), fmt, clippy `-D warnings`, determinism, cargo-deny, 29 web tests, npm licences; `just e2e` 9/9 with axe scans; `just bundle`; `just fresh-install-test`. |

## Decision

**M8 passes** for a **Linux-only, single-site concierge pilot**. The written criterion (no
critical finding) holds, and no High finding is open after two review rounds. "Pilot-ready" here
means ready for a supervised pilot under NDA, not general availability.

## Open conditions

1. **Fresh install on a clean machine** (a separate VM with systemd as PID 1, a supported
   distribution, no build tools) has not been done; repeat `deploy/README.md` there and time it
   before the first pilot install.
2. **Windows:** no analyzer sandbox (Job Objects not implemented) → no Windows server in pilots.
   aarch64 seccomp handling was checked by a BPF interpreter test only, not on hardware.
3. **Security residuals accepted for the pilot** (ADR-0031/0032): analyzer runs under the same
   uid as the server (separate uid in v1 container mode); `stat` outside the job folder (Low);
   `two_admin_rule` off by default (the residual is shown on the approval); a host owner or the
   service user holds `server.key` and can re-sign (RR-2) — whole-folder rollback is only
   detected via the journal head, a checkpoint copy or an exported approval anchor;
   `lp_intake::FsSource` (CLI only) still walks by path; per-address rate limits belong at the
   reverse proxy (N-09).
4. `pnpm audit` / npm VEX not run (offline container); real SSO, PostgreSQL and the TLS proxy
   setup untested.
   *Update 2026-12-16:* the TLS proxy setup was tested in a container with nginx 1.24.0
   (Ubuntu 24.04) and a self-signed certificate (`deploy/bundle/tls-proxy-test.sh`; results in
   `deploy/README.md` "TLS reverse proxy: tested nginx example"). A VM, a proxy on another host
   and a browser over this setup are still untested.
5. Conditions carried over: manual accessibility pass and German review (ADR-0027); WEB-09
   vendor reconciliation on the page; GuardLogix standard-writes-safety flag and Rockwell
   manuals (ADR-0028, L-45); real TIA/Studio 5000 exports (ADR-0022/0023, L-42); holdout2
   unexpected unknown 6.1 % (SD graphical networks, protected L5X content).
6. Release root-key custody (D-09) before any bundle leaves our hands signed with a non-test key.

## Consequences

The next step is the first concierge pilot (founder: NDA, real exports) together with the open
conditions above. No further milestone gate is defined after M8 in the master prompt; later work
is planned from pilot feedback.
