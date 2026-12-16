# ADR-0027: M7 gate (web app: review and approval workflow)

- **Status:** Accepted, with open conditions
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation of gate decisions (ADR-0021)
- **Related:** master prompt §8 (M7: "Review & approval workflow, SSO/RBAC, dashboards. Core
  journeys pass E2E tests; accessibility checks pass (WCAG 2.2 AA target)"), ADR-0006, ADR-0007,
  ADR-0009, ADR-0010, ADR-0011, ADR-0021 (D-02, D-12), ADR-0026, `services/api/DESIGN_NOTES.md`,
  `apps/web/DESIGN_NOTES.md`, `crates/lp-pipeline/DESIGN_NOTES.md`, `crates/lp-evidence/DESIGN_NOTES.md`

## Evidence

| Criterion | Result |
|---|---|
| Review & approval workflow | lp-server: projects, change analyses from allowlisted folders, states draft → in review → approved / rejected / needs analysis; four-eyes `lp.four-eyes.default@1` (author and sender-back cannot approve, D-12); approval needs Safety-approver role, reason ≥ 15 chars, confirmation and password re-authentication; inputs re-analysed before signing (`409 inputs.changed`); signed change record + signed `approval/v1` statement; hash-chained audit log incl. project/user creation and role changes. |
| SSO / RBAC | Local accounts (Argon2id), sessions (HttpOnly, SameSite=Strict, Secure behind TLS), CSRF, lockout, RBAC matrix, admin UI for users and roles. SSO: `IdentityProvider` trait + OIDC stub (no external calls) — real OIDC/SAML is open (condition 2). |
| Dashboards | Per-project counts by state, reviews waiting for me, recently flagged verdicts (accessible tables/stat tiles). |
| **Core journeys pass E2E** | Lead re-ran `just e2e`: **8/8 Playwright tests** — admin adds users/project/roles; engineer creates analyses (with and without vendor list); own approval refused; reviewer dashboard; mouse and keyboard-only approval; record + approval download and `logicproof verify --approval --vendor-compare` passes offline; approval against the wrong record fails. |
| **Accessibility (WCAG 2.2 AA target)** | axe-core (WCAG 2.0/2.1/2.2 A+AA) on every screen, light and dark theme, EN and DE: **0 violations**; reflow at 320 CSS px with no horizontal scroll; keyboard-only approval with visible focus checked on each control. Automated checks only (condition 1). |
| Shared pipeline | `lp-pipeline` replaces three copies (CLI, record, server); old vs new binaries byte-identical on diff/impact/record/verify outputs; pinned hashes, `lp-eval ci_subset`, CLI≡server and record determinism tests unchanged. |
| ADR-0026 condition 1 | Closed: `record-binding/2` binds the vendor-compare list (file SHA-256, content hash, `typed_by`) whenever it is used; verify recomputes it; /1 records stay valid. |
| Quality gates (lead) | `just ci`: 623 Rust tests (+7 ignored), 25 Vitest, fmt, clippy `-D warnings`, determinism, cargo-deny, npm licences; `just e2e` 8/8. No new dependencies in the second slice. |

## Decision

**M7 passes** on its acceptance criteria with automated accessibility evidence. Decisions on the
open questions from the M7 work:

- **Personal data in signed files (Q-EV-6, D-02/L-31):** `approval/v1` must carry only the
  pseudonymous reviewer id and role, not the display name; names are resolved from the identity
  register, which can be redacted. Change before v0.5 (bump to `approval/v2`; verifiers keep
  accepting v1).
- **Offline `lp-server user-add` (Q-EV-7):** must be audit-logged like UI-created accounts.
- **Vendor list `typed_by`:** in the server, the authenticated author is recorded as the
  typist; free text remains only in the CLI, labelled "stated, not authenticated".
- **Analysis process boundary (ADR-0006):** the in-process analysis is accepted for M7; moving
  it behind the `lp-analyzer` sandbox is an M8 hardening item. File storage instead of
  PostgreSQL (ADR-0007) is accepted for v0.5 single-site pilots; PostgreSQL in v1.

## Open conditions

1. Manual accessibility pass (NVDA/JAWS/VoiceOver, real zoom and text spacing, forced colours,
   narrow-width focus order; list in `apps/web/DESIGN_NOTES.md` WEB-08) before v0.5.
2. Real SSO (OIDC; SAML if pilots need it) — v1, or v0.5 if a pilot requires it.
3. `approval/v2` without display name; audit offline user creation; server-side `typed_by`.
4. Analysis behind the `lp-analyzer` sandbox (M8).
5. German strings reviewed by a native speaker (UX-Q11, founder).
6. The analysis page does not yet render the vendor-compare reconciliation (it is in the JSON
   result) — WEB-09.
