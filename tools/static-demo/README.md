# Static web demo (no server)

Builds a clickable demo of the web app (`apps/web`) that runs without `lp-server`, for
publishing as a private static page (served by relative path, in a sandboxed iframe, under
a strict CSP, with no backend). All data is **SYNTHETIC**.

The demo is not a mock-up. `capture.py` runs the real `lp-server` and `lp-analyzer` on
loopback, scripts the review journey over HTTP (as `tests/e2e` and
`deploy/bundle/smoke.py` do) and records the responses. A small fetch shim then serves those
recorded responses in the browser.

## Build

```sh
pnpm install --frozen-lockfile      # once
tools/static-demo/build-demo.sh     # output: tools/static-demo/dist-demo/ (gitignored)
node tools/static-demo/test-demo.cjs [dist-demo] [screenshot folder]
```

`build-demo.sh` runs these steps:

1. `cargo build` of `lp-server`, `lp-analyzer` and `lp-cli`. Set `LP_DEMO_SKIP_CARGO=1` to
   reuse existing binaries. `CARGO_TARGET_DIR` is honoured.
2. `capture.py` runs the capture in a temp folder that is deleted afterwards:
   - it builds the inputs, generates a throw-away key and starts the server;
   - it runs the journey and writes `demo-data.js`.
3. It runs `vite build --base ./` of `apps/web` into a temp folder. The committed Vite
   config and the web sources are not changed.
4. `assemble.py` assembles `dist-demo/`:
   - the web build;
   - `demo-data.js`, `demo-shim.js` and `demo-shim.css`;
   - in `index.html`: the title "LogicProof demo" and a `claude:search` meta tag.

Re-run it after changes to `apps/web` or the API. `LP_DEMO_OUT=<dir>` writes the demo
somewhere else.

## Content

Inputs are built from fixtures already in the repository, with one named edit per analysis:

| Project | Analysis | Edit | Verdicts | Status at start |
|---|---|---|---|---|
| Press line 7 (TIA Portal style; `crates/lp-safety/tests/projects/press`) | CA-0001 Release interlock: AND changed to OR (with a typed vendor-compare list) | `SafetyMain` AND → OR | SF-03 affected (V2, evidence path), SF-01 not affected | in review |
| | CA-0002 Scaling factor in standard FC Scale | `Scale` ×2 → ×4 | all not affected | approved |
| Robot cell GLX (GuardLogix-style L5X; `crates/lp-eval/corpus-holdout2/GLX`) | CA-0003 STO channel B delay preset | `Sto_Delay` preset 500 → 2000 | SF-01 affected (restart-only) | approved |
| | CA-0004 Speed scaling in SpeedCalc | ST division changed | SF-03 affected | in review |
| | CA-0005 Unscheduled OldProg writes Std_Speed | `MOV(0,…)` → `MOV(500,…)` in an unscheduled program | SF-03 unknown (V3 not-scheduled) | in review |
| | CA-0006 Alarm counter rollover limit | standard alarm rung | all not affected | draft |

There are three demo accounts, and any password is accepted:

- `reviewer` (Demo Reviewer): Safety approver. The demo starts signed in as this account,
  on the Press line 7 analysis list.
- `author` (Demo Author): Author and Safety approver. Holding both roles shows the
  four-eyes refusal.
- `admin` (Demo Admin): administrator.

The reviewer set her own password during the capture, because of four-eyes rule F-05.

## What the shim simulates

`shim/demo-shim.js` replaces `window.fetch` for `/api/` paths only. It answers from
`window.__LP_DEMO__` and keeps its state in memory; a reload starts over.

**Simulated actions:**
- **Sign-in and sign-out.** Sign-in accepts any password for the three accounts.
- **Send to review.** The author can send CA-0006 to review.
- **Approve.** Approval needs a reason, the statement and a password, as in the real app.
  Approving any analysis that is in review shows the signed approval recorded during the
  capture. That approval carries the capture's prepared reason; a note says so.
- **Own password change.** The demo answers 204 and stores nothing.

**Refusals.** These come from the captured `actions` of the analysis, for example
`four-eyes.author` (403) or `workflow.status` (409).

**Lists.** The project, projects and dashboard responses are patched to match the current
statuses.

**Not simulated.** Run analysis, users, projects, roles, reject and send back answer
`501 demo.not-simulated`. The demo shows a note that the on-premises server is needed.

**Downloads.** Record, approval statement, result and public key are disabled. A note says
"downloads are disabled in the demo".

**Notice bar.** A bar above the app reads: "Demo with synthetic data. No server: actions are
simulated in your browser. LogicProof flags and explains; a person reviews the evidence."
It follows the app's EN/DE switch (`<html lang>`) and its light/dark theme (design tokens).

## Data hygiene

`capture.py` checks every capture and fails if any of these is broken:

- **Host paths.** Absolute paths of the build machine (the work folder, the repository,
  `$HOME`) are replaced with `/srv/logicproof/inputs`. The build fails if any `/tmp`,
  `/home` or `/root` path is left.
- **Keys.** No private key material is allowed. The data is checked for the PEM marker and
  for the key body. The server public key is included.
- **Passwords.** No capture password is allowed.
- **CSRF tokens.** They are replaced with `demo`.
- **Names.** People are the demo accounts only. Register owners in the fixtures are
  placeholders ("Safety engineer A", "SYNTHETIC holdout2 evaluator") and do not appear in API
  responses.

## Public deployment (Vercel)

The demo is deployed as a static site at <https://logicproof-demo.vercel.app> (first
deployed 2026-12-16; SYNTHETIC data only, no backend, `noindex`). `vercel.json` (copied into
the build by `assemble.py`) sends the strict CSP of `index.html` as an HTTP header, plus
`frame-ancestors 'none'`, `nosniff`, `no-referrer` and `X-Robots-Tag: noindex`. To redeploy
after `build-demo.sh`:

```sh
cd tools/static-demo/dist-demo   # or the LP_DEMO_OUT folder, renamed logicproof-demo
VERCEL_TELEMETRY_DISABLED=1 npx vercel deploy --prod --yes --token "$VERCEL_TOKEN"
```

Never commit a token. Customer code or customer data must never be put into this demo.

## Hosting constraints checked by `test-demo.cjs`

- **Serving and sandbox.** The demo is served by relative path in an iframe with
  `sandbox="allow-scripts allow-same-origin allow-forms"`.
- **CSP.** The test uses `default-src 'self'; script-src 'self' 'unsafe-inline'; style-src
  'self' 'unsafe-inline' https://fonts.googleapis.com; font-src https://fonts.gstatic.com
  data:; img-src data: blob: 'self'; connect-src 'self'`. The app's own stricter meta CSP
  stays in `index.html`, and the shim needs no inline script or style.
- **Journey.** Start page, sign-out, wrong and right sign-in, dashboard, projects, affected
  analysis with evidence path, approval with re-authentication, signed record, download
  note, unknown verdict (L5X), German, dark theme, author send-to-review with the four-eyes
  explanation, admin users.
- **Failures.** The test fails on any of these: a console error or warning (except
  Chromium's warning about the host's own sandbox flags), a CSP violation, a failed
  request, a request to another host, an HTTP error, a dialog or a download.

This page is decision support material: LogicProof flags and explains; a qualified person
reviews the evidence and decides.
