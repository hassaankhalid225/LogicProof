# End-to-end and accessibility tests (M7)

Playwright drives headless Chromium against a **real `lp-server`** serving the **built web
app**. `global-setup.ts` builds `lp-server`, `lp-analyzer`, `lp-cli` and `apps/web`, then
creates a fresh temp folder with synthetic inputs (the press fixture from
`crates/lp-safety/tests` as the old version, and a copy with `AND` changed to `OR` in the SF-03 release interlock as the new
version), writes a typed vendor-compare list, generates a signing key with `logicproof keygen`, adds
only the administrator account (offline `lp-server user-add`) and starts the server on a free
loopback port.

`journey.spec.ts` covers the M7 acceptance journey:

1. Login page in EN and DE, localised error on a wrong password.
2. The administrator adds the accounts `eng` and `rev` on the Users page (a weak password is
   refused; password fields are cleared and the password appears nowhere), creates the
   project and sets roles on the project page.
3. The engineer (Author + Safety approver) creates an analysis with a typed vendor-compare
   list through the UI (no "typed by" field: the server binds the signed-in author); a `..`
   path is refused; the analysis runs as a job in `lp-analyzer` and the page opens it when
   done; SF-03 is Affected (rule V2, evidence path),
   SF-01 Not affected, VT-03 suggested; the analysis is sent to review; the four-eyes
   explanation replaces the approve form, and the API answers `403` with `four-eyes.author`.
   A second analysis (no list) is sent to review.
4. The reviewer's dashboard shows both reviews waiting and the flagged SF-03 verdicts.
5. Because one administrator set the passwords of both `eng` and `rev`, the reviewer is
   first refused (`four-eyes.same-admin`, M8 security review F-05) and sets her own password
   on the Password page.
6. The reviewer approves the first analysis with reason, statement and password; the signed
   record, the signed approval statement and the public key download.
7. Keyboard only (Tab, Enter, Space, typing): the reviewer signs in, opens the second review
   from the dashboard, approves it and downloads both files; each control reached shows a
   focus indicator.
8. `logicproof verify --vendor-compare … --approval …` re-runs the analysis and checks both
   records and approval statements (`approval/v2`, no reviewer name in the file): exit code 0;
   an approval against the other record fails.
9. Reflow at 320 CSS px (400 % zoom): no horizontal scrolling on the main pages.

`release.spec.ts` is the release evidence pack journey (ADR-0040; PRD J5, J6): with its own
accounts and an approved analysis, the safety reviewer records test results on the Releases
page; the release manager is first refused with the list of missing items, then creates a
release, downloads the pack, and `logicproof verify-pack` checks it offline (one changed byte
in `EP-07` fails and is named); serial numbers are assigned and the serial timeline opens;
axe WCAG 2.2 A/AA on both pages in EN and DE, and reflow at 320 CSS px.

`wcag22.spec.ts` is the scripted WCAG 2.2 AA pass and the vendor reconciliation check
(ADR-0027 conditions 1 and 6). It creates its own accounts, project and analyses through the
API, then checks:

- the reconciliation on the analysis page (WEB-09, every status, the binding, German);
- per page, in light, dark, 200 %, 400 %, 200 % text, text spacing and forced colours:
  - a keyboard walk: visible focus, focus not obscured, no trap, skip link first;
  - ARIA snapshots: every control has a name;
  - headings and landmarks;
  - target size;
  - axe;
- focus after sign-in, sign-out and an approval decision;
- the approval error summary;
- paste into password fields;
- the administrator chain on the approval card.

The e2e server runs without the two-admin rule. The pending-administrator flow is covered by
Vitest (`apps/web/src/pages/prepilot.test.tsx`).

To keep the evidence (`report.json`, `aria/*.yaml`, screenshots), set
`LP_E2E_A11Y_OUT=<folder>`. To record findings without failing, set
`LP_E2E_A11Y_REPORT_ONLY=1`. Results and what still needs a human are in
`docs/user-guide/ACCESSIBILITY_REVIEW.md`.

`trace-cap.spec.ts` checks the display cap of the traceability graph (ADR-0045 follow-up,
ADR-0047). It writes a SYNTHETIC `wide` copy of the press project under the input root (the
standard block `Line` also ANDs 300 extra input tags into the safety DB, in both versions), so
SF-03's graph has more elements than the page shows (250). The API answer is cut at the cap
and keeps the evidence (no affected element hidden); the page shows the truncation note in EN
and DE with the numbers of the answer, exactly the elements of the answer, the affected
SafetyMain block, and passes axe.

`sso.spec.ts` is the single sign-on journey (ADR-0041). It starts the **test-only** mock
OpenID Connect provider (`lp-oidc-mock`, 127.0.0.1, a throwaway TLS CA and test keys; the
browser context ignores the throwaway certificate, lp-server trusts only that CA) and a second
`lp-server` with an `sso` section, then: an unknown identity signs in and is told to wait for an
administrator; the administrator creates the account from the request on the Users page; the
person signs in with the provider, the approval form asks for a fresh sign-in at the provider
in a new tab (`prompt=login`) instead of a password, the approval succeeds and the signed
approval names `oidc`; signing out continues to the provider's logout page. Last, it uses up
the sign-in rate limit and checks the server's "Too many sign-in attempts" page (ADR-0062):
English and German, the wait time, keyboard focus on **Back to sign-in**, and that a script's
`fetch()` still gets the problem JSON. Each LogicProof screen on the way is scanned with
axe-core (light theme).

Each screen is scanned with axe-core (`@axe-core/playwright`, MPL-2.0, unmodified) for the
WCAG 2.0/2.1/2.2 A and AA rule tags in the light and the dark theme, in English and German
where shown. Animations are disabled
(`reducedMotion: "reduce"`) so contrast is measured on final colours. Automated rules cover
only part of WCAG 2.2 AA. The manual checks that remain (real screen readers, real high
contrast) are listed in `docs/user-guide/ACCESSIBILITY_REVIEW.md`.

## Running

```sh
just e2e
# or, with screenshots and the temp folder kept for inspection:
LP_E2E_SHOTS=/tmp/lp-shots LP_E2E_KEEP=1 just e2e
```

`just e2e-pg` runs the same journeys with the main server on a throwaway local PostgreSQL
cluster (`tools/pg-test/with-temp-cluster.sh`, ADR-0044); the SSO spec's own server stays on
the file store.

Environment: `LP_E2E_SKIP_BUILD=1` (reuse existing builds), `LP_E2E_CHROMIUM=<binary>` (use
this Chromium), `CARGO_TARGET_DIR` (where the binaries are). Playwright finds its browser
through `PLAYWRIGHT_BROWSERS_PATH`; the suite never downloads one. That is also why `just e2e`
is not in CI: hosted runners would have to run `playwright install`, which needs network
access. CI runs `just e2e-check` only.
