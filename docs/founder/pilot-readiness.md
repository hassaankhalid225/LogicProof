# Pilot readiness: every open item, who does it, in which order

**Prepared:** 2026-12-17 from `docs/STATUS.md` (Next steps, Open questions for the founder),
`docs/decisions/ADR-0030-m8-gate.md`, ADR-0027, ADR-0033, ADR-0041 and
`docs/legal/OPEN_QUESTIONS.md`. Times are ESTIMATES. Status is as of 2026-12-17.

**Pilot scope today (ADR-0030):** one Linux server, one site, concierge pilot under NDA,
local accounts (no single sign-on), Siemens first. Windows servers and SSO are out of scope
until their own conditions below are met.

## 1. The short version (do these first)

| # | Item | Owner | Time (ESTIMATE) | Blocks the pilot? | Packet |
|---|---|---|---|---|---|
| 1 | Vercel account two-factor authentication | Founder | 10 min | **Done 2026-12-18** (founder: "hn ho gya"; recovery codes stored by the founder) | §3.2 below |
| 2 | Release-key custody decision (D-09) | Founder | 1 h to decide; 2–3 h ceremony later | **Decided 2026-12-18 (ADR-0063)**; ceremony still to do | §3.3 below |
| 3 | Send the lawyer brief (P0 items, NDA template) | Founder → counsel | 30 min to send | Yes (NDA before any customer export) | [lawyer-brief.md](lawyer-brief.md) |
| 4 | Clean-VM install session | Founder or IT person | 1 h per distribution | Yes (ADR-0030 condition 1) | [vm-install-session.md](vm-install-session.md) |
| 5 | Screen-reader test | Accessibility tester | 3–4 h per pair | Yes (ADR-0030 condition 5) | [screen-reader-test.md](screen-reader-test.md) |
| 6 | German review | Native German safety engineer | 1–2 days | Yes for a German pilot site (ADR-0030 condition 5) | [german-review/README.md](german-review/README.md) |
| 7 | Order the standards | Founder | 30 min | No (closes research gaps) | [standards-and-purchases.md](standards-and-purchases.md) |
| 8 | First pilot customer: NDA, synthetic dry run, real exports | Founder + customer | see packet | This *is* the pilot | [pilot-customer-pack.md](pilot-customer-pack.md) |

GitHub Actions billing, which blocked every CI job until 2026-12-16, **appears to be
fixed**: see §3.1.

## 2. Order and dependencies

```
Vercel 2FA ─────────────────────────────────────────────── (independent, by 20 Jan 2027)
GitHub billing ── done? ── lead fixes the 4 failing CI jobs ── aarch64 evidence (cond. 2)
D-09 decision ── key ceremony ── first bundle signed with a real key ── bundle to pilot
Lawyer: L-20 NDA ── NDA signed with customer ── real exports ── pilot analysis
Lawyer: L-39, L-37..L-40 ── bundle may be handed to a pilot site
Lawyer: L-30 safe-harbour wording ── CVD policy live ── first pilot install
Lead builds bundle (just bundle-el9, test key is fine) ── VM session ── cond. 1 closed
VM from the session (optional) ── screen-reader test against it ── cond. 5 (a11y) closed
German workbook ── native review ── lead applies texts ── cond. 5 (German) closed
Lawyer: L-42 ── TIA Portal + STEP 7 Safety licence ── our own test exports
Rockwell manuals (L-45) ── only before a Rockwell pilot
External lp-oidc review ── only if the pilot wants SSO
Windows second review + host run ── only before a Windows pilot
Patent FTO (L-16) ── before pilot *sales* (paid pilots)
```

The VM session and the screen-reader test can share one VM: after
`clean-vm-check.sh` the server has accounts, a project and an analysis on SYNTHETIC data.

## 3. Items in detail

### 3.1 GitHub Actions billing

- **What it was:** every CI run on the development branch ended at once with "The job was
  not started because recent account payments have failed or your spending limit needs to
  be increased" (40 runs, checked 2026-12-16; STATUS, ADR-0037 entry).
- **Status 2026-12-17:** CI run `50145963592` (commit `7b84994`, started 2026-12-17
  20:06 UTC) **started its jobs**. Checked through the Actions API at about 20:16 UTC: 9 jobs
  passed, including **"Analyzer sandbox (Linux arm64, real kernel)"** (the `aarch64-sandbox`
  job ADR-0030 condition 2 waits for), Rust on Linux arm64, the offline bundle +
  fresh-install tests on x86-64 and arm64, determinism on Linux x86-64 and arm64,
  cargo-deny, gitleaks and the web checks.
  Four jobs failed for engineering reasons (lead to fix, not a founder task):
  - `npm advisories`: `target/npm-audit-record.json` could not be written (no `target/`
    folder on a fresh runner);
  - `Rust (windows-latest)` and `Determinism (windows-latest)`: `just` reports
    `recipe 'ci' has unknown dependency 'secrets'` after an `install-action` bash start-up
    failure on the Windows runner;
  - `Fuzz smoke (nightly, Linux)`: `can't find crate for 'core'` when building the fuzz
    targets.
  `Rust (ubuntu-latest)` was still running at the time of the check.
  **Lead update 2026-12-17:** all four fixed (`74f890a`; one more Windows-only lint in
  `lp-cas` fixed afterwards). In run `50155387159` (`88ec8dd`) every job passed except
  `Rust (windows-latest)` (that lint), including "Determinism across OSes (FR-042)" over
  Linux x86-64, Linux arm64 and Windows. ADR-0030 condition 2 (arm64 runtime evidence) is
  closed by the lead on the green `aarch64-sandbox` runs.
  **Lead update 2026-12-18:** first fully green run: `50204520196` (`3bf5305`), all 15 jobs
  green, including `Rust (windows-latest)` and `Rust (ubuntu-24.04-arm)`. Getting there fixed
  two real product bugs (the Windows result cache never filled; a concurrency bug in the
  shared object store that could leave no copy of an object) besides Unix-only test
  assumptions.
- **Founder action now:** none, unless jobs stop starting again. If they do:
  1. Personal account: profile picture → **Settings** → **Billing & Licensing** →
     **Payment information** → **Edit** under "Payment method"; update the card or PayPal
     funding source. (Organisation: profile picture → **Your organizations** → **Settings**
     next to the organisation → **Billing & Licensing** → **Payment information**.)
     Source: GitHub Docs, "Managing your payment and billing information",
     https://docs.github.com/en/billing/how-tos/set-up-payment/manage-payment-info
     (read 2026-12-17).
  2. Check the budgets: https://github.com/settings/billing → **Budgets and alerts**. GitHub
     says user-level budgets "always enforce a hard stop", and that without a valid payment
     method Actions "usage is blocked once you consume the included compute usage". Sources:
     https://docs.github.com/en/billing/how-tos/set-up-budgets and
     https://docs.github.com/en/billing/concepts/product-billing/github-actions
     (both read 2026-12-17).
  3. A declined card: GitHub Docs, "Troubleshooting a declined credit card charge",
     https://docs.github.com/en/billing/managing-your-billing/troubleshooting-a-declined-credit-card-charge
     (read 2026-12-17).
  4. Re-run the latest CI run (Actions tab → the run → **Re-run all jobs**).
- **Done evidence:** a CI run in which every job starts; the lead records the run id. ADR-0030
  condition 2 (aarch64 part) can close on a green `aarch64-sandbox` run; the lead decides.
- **Note:** whether the repository belongs to a personal account or an organisation decides
  which path in step 1 applies; GitHub's wording of the error message itself is not on the
  pages above (it is from the Actions run logs).

### 3.2 Vercel account two-factor authentication

- **Why:** the private demo is deployed at https://logicproof-demo.vercel.app (SYNTHETIC
  data, no backend). Whoever controls the Vercel account controls what that URL serves.
  Vercel's documentation says: "All Vercel users must set up an authenticator app by
  **January 20, 2027**." Source: Vercel Docs, "Two-factor Authentication",
  https://vercel.com/docs/two-factor-authentication (page dated 2026-11-08; read 2026-12-17).
- **Who / time:** founder, 10 min (ESTIMATE). Needs a phone with an authenticator app or a
  password manager that supports TOTP.
- **Steps (from that page):**
  1. Open https://vercel.com/account/settings/authentication?setup=authenticator and sign in.
  2. In the authenticator app, add an account and scan the QR code (or type the setup key).
  3. Enter the six-digit code; select **Enable** if asked.
  4. Download or copy the **recovery codes** to a safe place (password manager or paper in a
     safe), then confirm you saved them.
  5. Back in https://vercel.com/account/settings/authentication check that two-factor
     authentication shows **Active/Enabled** and "Authenticator App (TOTP)" shows
     **Enrolled/Added**.
  6. Optional: add a passkey under **Sign-in Methods** → **Passkeys** → **Add**.
  7. If the demo sits in a Vercel team, a team owner can require 2FA for all members
     ("two-factor enforcement", https://vercel.com/docs/two-factor-enforcement; not read).
- **Send back:** one line "Vercel 2FA on, recovery codes stored" (never the codes).
- **Closes:** a founder housekeeping item (not an ADR condition).

### 3.3 Release-key custody (D-09)

- **Why:** the offline bundle is signed with a throwaway TEST key today. ADR-0030
  condition 6: custody must be decided "before any bundle leaves our hands signed with a
  non-test key". The proposal is `docs/security/RELEASE_KEY_CUSTODY.md`.
- **Who / time:** founder, about 1 h to read §3–§5 and decide (ESTIMATE). The key ceremony
  itself, later, takes 2–3 h with two people (ESTIMATE).
- **Steps:** answer the six check boxes in `RELEASE_KEY_CUSTODY.md` §5:
  1. accept, change or reject the recommendation (one offline Ed25519 file key, two
     custodians, now; offline root + expiring signing key before general availability;
     hardware token later);
  2. name the two custodians and the two storage places;
  3. choose the media encryption tool and the offline signing machine;
  4. choose where the key fingerprint is published (contract annex, operator guide, website);
  5. rotation period for the later signing key (proposed: 1 year);
  6. budget for hardware tokens and the Windows Authenticode certificate.
- **Send back:** the six answers in plain text. The lead writes the ADR that amends ADR-0012
  "Keys" and updates `deploy/README.md` "Keys".
- **Also decide (STATUS open question, with counsel):** the CRA support period (D-09; L-35).
- **Done evidence:** the ADR, then a ceremony record with the key fingerprint.

### 3.4 Clean-VM install (ADR-0030 condition 1)

Packet: [vm-install-session.md](vm-install-session.md). Done evidence: timing sheet under
30 minutes, `report.txt` with no FAIL row, the step-0 values, and the founder's decision on
any Landlock WARN rows (accepted residuals are listed in ADR-0030 condition 3).

### 3.5 Screen-reader test (ADR-0027 condition 1, ADR-0030 condition 5)

Packet: [screen-reader-test.md](screen-reader-test.md). Done evidence: filled results table
for NVDA + Firefox (or Chrome) on Windows and VoiceOver + Safari on macOS, no open "Fail"
in a must-pass row, and the list of defects for the lead.

### 3.6 German review (ADR-0027, ADR-0030 condition 5; UX-Q08, UX-Q11)

Packet: [german-review/README.md](german-review/README.md). Done evidence: the reviewed CSV;
the lead's import report; German texts updated and the "ENTWURF"/"Arbeitsübersetzung"
markers removed by the lead after `just ci`.

### 3.7 Lawyer items

Packet: [lawyer-brief.md](lawyer-brief.md). Pilot-blocking (P0): L-01, L-02, L-03, L-10,
L-14, L-16, L-18, L-20, L-22, L-30, L-36; conditional P0: L-31 (pilot runs v1 with real
users), L-39 (pilot receives the offline bundle). Also D-02 (retention of approver names,
L-31) and D-03 (licences outside the allow-list, L-37..L-40) from the STATUS open questions,
and the final proprietary licence wording (L-01; `LICENSE` is a placeholder).
Done evidence: counsel's written answers; the lead records them in `OPEN_QUESTIONS.md`.

### 3.8 NDA and real exports (ADR-0030 condition 5; ADR-0022/0023)

Packet: [pilot-customer-pack.md](pilot-customer-pack.md). Depends on L-20 (NDA template).
Real TIA safety exports remain the biggest validation gap (STATUS Next steps 4).

### 3.9 Rockwell manuals (L-45; ADR-0028 condition 1)

- **Why:** Rockwell manuals returned HTTP 403 to automated downloads, so instruction
  semantics beyond public samples stay `UNVERIFIED` (`crates/lp-l5x/M3_VERIFICATION.md`).
  Needed **before a Rockwell pilot only**.
- **Who / time:** founder, about 1 h (ESTIMATE; `docs/research/09-gap-closing-log.md` also
  says "one hour").
- **Steps:** in a normal browser, sign in to Rockwell's literature library if it asks, and
  download: 1756-RM003 (*Logix 5000 Controllers General Instructions*), 1756-RM012,
  1756-RM014 (Import/Export), 1756-RM015, 1756-UM543, 1756-UM900, LDSDK-GR001 (Logix
  Designer SDK), the SDK licence text, and the "Rockwell Software and Cloud Services
  Agreement" page (for counsel). These are the codes our docs cite
  (`docs/research/09-gap-closing-log.md`, `crates/lp-catalog/data/rockwell.json`); titles
  other than RM003 and RM014 are not restated here because we could not read the covers.
  Note the publication code, revision letter and date printed on each cover.
  Store them outside the repository (licence unclear). Ask counsel L-45 whether we may cite
  from them.
- **Send back:** the list of files with publication code, revision letter and date, and
  where they are stored. Do not commit the PDFs.
- **Done evidence:** the lead (or an agent) verifies catalogue entries against the manuals
  and marks them; ADR-0028 condition 1 closes.

### 3.10 External lp-oidc review (only if the pilot wants single sign-on)

- **Why:** ADR-0041: SSO "in a pilot needs an external security review of `lp-oidc` (own
  HTTP/1.1 client and JOSE checks) first". Without SSO the pilot uses local accounts, which
  is the default.
- **Who / time:** an external application-security reviewer; scoping call 1 h (ESTIMATE).
  Review effort is the reviewer's estimate.
- **Steps:** decide with the customer whether SSO is needed. If yes: send the reviewer
  `crates/lp-oidc/`, ADR-0041, `docs/user-guide/single-sign-on.md`,
  `docs/security/FUZZING.md` (oidc targets) and the internal review being written in wave 3.
  Also test against the customer's real identity provider: whether Entra ID returns
  `auth_time` for `max_age=0` is `UNVERIFIED` (ADR-0041).
- **Done evidence:** the reviewer's report with no open Critical/High finding.

### 3.11 Windows review (only before a Windows pilot)

- **Why:** ADR-0033: the Windows analyzer sandbox (`crates/lp-analyzer/src/sandbox/windows.rs`)
  is compiled and linted only, never run. Conditions: a second reviewer reads every `unsafe`
  block, and the code runs on a real Windows host. Until then pilots stay Linux-only.
- **Who / time:** a Rust developer with Windows experience, 0.5–1 day (ESTIMATE), plus a
  Windows machine.
- **Done evidence:** review notes per `unsafe` block and a log of the sandbox tests on Windows.

### 3.12 Patent freedom-to-operate (L-16)

- Before **pilot sales** (a paid pilot). Brief for patent counsel: `docs/legal/FTO_BRIEF.md`
  (EP2495625 first). Time: counsel's. Done evidence: written FTO opinion.

### 3.13 Standards purchase

Packet: [standards-and-purchases.md](standards-and-purchases.md).

### 3.14 Other founder items from STATUS

| Item | Why | Done evidence |
|---|---|---|
| Functional-safety advisor | Reviews the concierge method (`docs/validation/CONCIERGE_PILOT.md` "to be reviewed by a functional-safety advisor"), UX-Q04/UX-Q05 | Advisor named; review notes |
| TIA Portal + STEP 7 Safety licence for our own test exports | Strongest M2/M4 evidence (STATUS Next steps 6) | After counsel answers L-42; licence bought |
| Professional indemnity insurance | `CONCIERGE_PILOT.md` §5 "before the first paid pilot" | Policy in place |
| Manual review of blocked sources | `docs/research/09-gap-closing-log.md` "Blocked — needs manual review" | Notes per row |
| Customer outreach | `docs/validation/OUTREACH.md`; no German cold e-mail (UWG §7) | First pilot customer |
| Decide whether NFR-002 is a pilot blocker | A one-file change on a 2,000-POU project takes ≈ 80 s (target < 30 s; met at 600 modules, ≈ 20 s). ADR-0046/0050: reuse would not help on our synthetic data; real pilot data decides. | Founder decision recorded in STATUS |

## 4. ADR-0030 conditions at a glance

| # | Condition | Status 2026-12-17 | Who closes it | Done when |
|---|---|---|---|---|
| 1 | Fresh install on a clean VM (systemd PID 1, supported distribution, no build tools) | Done in containers (Debian 12, Ubuntu 24.04, Rocky 9); **not on a real VM** | Founder / IT person | VM session passes ([vm-install-session.md](vm-install-session.md)) |
| 2 | Windows: no sandbox run → no Windows server; aarch64 seccomp checked by interpreter only | Windows open (§3.11). aarch64: `aarch64-sandbox` CI job **passed on 2026-12-17** (run `50145963592`) | Lead confirms aarch64; Windows reviewer | Lead closes aarch64 part; Windows only before a Windows pilot |
| 3 | Security residuals accepted for the pilot | Accepted by the lead (ADR-0031/0032); kernel-dependent Landlock layers on stock kernels to be seen on the VM | Founder accepts or rejects any WARN from the VM run | Founder's one-line decision |
| 4 | pnpm audit / SSO / PostgreSQL / TLS proxy untested | pnpm audit done (CI job needs a fix, §3.1); TLS proxy tested in a container; SSO not in the pilot (§3.10); PostgreSQL only if the site wants it (file store is default) | Lead; founder decides the pilot's store and SSO | Decision recorded; VM run of the proxy optional |
| 5 | Carried over: accessibility pass, German review, WEB-09, GuardLogix flag, Rockwell manuals, real exports, holdout2 unknown | WEB-09, GuardLogix flags, holdout2 unknown: **closed** (STATUS 2026-12-16). Open: screen readers (§3.5), German (§3.6), Rockwell manuals (§3.9, Rockwell pilots only), real exports (§3.8) | Testers, reviewer, founder, customer | Each packet's done evidence |
| 6 | Release root-key custody (D-09) | Proposal ready, no decision | Founder | ADR amending ADR-0012 |
