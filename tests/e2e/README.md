# End-to-end and accessibility tests (M7)

Playwright drives headless Chromium against a **real `lp-server`** serving the **built web
app**. `global-setup.ts` builds `lp-server`, `lp-cli` and `apps/web`, then creates a fresh
temp folder with synthetic inputs (the press fixture from `crates/lp-safety/tests` as the old
version, and a copy with `AND` changed to `OR` in the SF-03 release interlock as the new
version), generates a signing key with `logicproof keygen`, adds three accounts, starts the
server on a free loopback port and assigns roles through the API.

`journey.spec.ts` covers the M7 acceptance journey:

1. Login page in EN and DE, localised error on a wrong password.
2. The engineer (Author + Safety approver) creates an analysis through the UI; a `..` path is
   refused; SF-03 is Affected (rule V2, evidence path), SF-01 Not affected, VT-03 suggested;
   the analysis is sent to review; the four-eyes explanation replaces the approve form, and
   the API answers `403` with `four-eyes.author`.
3. A different reviewer approves with reason, statement and password; the signed record and
   the public key download.
4. `logicproof verify` re-runs the analysis on the input folders and checks the downloaded
   record: exit code 0.

Each screen is scanned with axe-core (`@axe-core/playwright`, MPL-2.0, unmodified) for the
WCAG 2.0/2.1/2.2 A and AA rule tags, in English and German. Animations are disabled
(`reducedMotion: "reduce"`) so contrast is measured on final colours. Automated rules cover
only part of WCAG 2.2 AA; manual checks (screen reader, zoom, keyboard order) remain.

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
