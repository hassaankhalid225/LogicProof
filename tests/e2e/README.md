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

Each screen is scanned with axe-core (`@axe-core/playwright`, MPL-2.0, unmodified) for the
WCAG 2.0/2.1/2.2 A and AA rule tags in the light and the dark theme, in English and German
where shown. Animations are disabled
(`reducedMotion: "reduce"`) so contrast is measured on final colours. Automated rules cover
only part of WCAG 2.2 AA; the manual checks that remain are listed in
`apps/web/DESIGN_NOTES.md` (WEB-08).

## Running

```sh
just e2e
# or, with screenshots and the temp folder kept for inspection:
LP_E2E_SHOTS=/tmp/lp-shots LP_E2E_KEEP=1 just e2e
```

Environment: `LP_E2E_SKIP_BUILD=1` (reuse existing builds), `LP_E2E_CHROMIUM=<binary>` (use
this Chromium), `CARGO_TARGET_DIR` (where the binaries are). Playwright finds its browser
through `PLAYWRIGHT_BROWSERS_PATH`; the suite never downloads one. That is also why `just e2e`
is not in CI: hosted runners would have to run `playwright install`, which needs network
access. CI runs `just e2e-check` only.
