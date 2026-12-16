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
2. `capture.py` runs the capture in a temp folder that is deleted afterwards (about 20 s):
   - it builds the inputs, generates a throw-away key and starts the server;
   - it runs the base journey, keeps the server's data folder, captures every GET and every
     download in that state, then replays each simulated write from the kept data folder
     (see "Scenarios");
   - it writes `demo-data.js` and the `files/` folder.
3. It runs `vite build --base ./` of `apps/web` into a temp folder. The committed Vite
   config and the web sources are not changed.
4. `assemble.py` assembles `dist-demo/`:
   - the web build;
   - `demo-data.js`, `files/`, `demo-shim.js` and `demo-shim.css`;
   - in `index.html`: the title "LogicProof demo" and a `claude:search` meta tag.

Re-run it after changes to `apps/web` or the API. `LP_DEMO_OUT=<dir>` writes the demo
somewhere else.

**Size** (build of 2026-12-16): `demo-data.js` about 1.3 MB, `files/` about 3.4 MB (101
files), the whole folder about 5.3 MB. Every response body is stored once by content
(`blobs`) and large members (the analysis result, the rendered diagrams) are stored once and
referenced, so the many captured states cost little; the download files are stored once by
their SHA-256.

## Content

Inputs are built from fixtures already in the repository, with one named edit per analysis:

| Project | Analysis | Edit | Verdicts | Status at start |
|---|---|---|---|---|
| Press line 7 (TIA Portal style; `crates/lp-safety/tests/projects/press`) | CA-0001 Release interlock: AND changed to OR (with a typed vendor-compare list) | `SafetyMain` AND → OR | SF-03 affected (V2, evidence path), SF-01 not affected | in review |
| | CA-0002 Scaling factor in standard FC Scale | `Scale` ×2 → ×4 | all not affected | approved, released in 7.2 |
| Robot cell GLX (GuardLogix-style L5X; `crates/lp-eval/corpus-holdout2/GLX`) | CA-0003 STO channel B delay preset | `Sto_Delay` preset 500 → 2000 | SF-01 affected (restart-only) | approved, released in 1.4 |
| | CA-0004 Speed scaling in SpeedCalc | ST division changed | SF-03 affected | in review |
| | CA-0005 Unscheduled OldProg writes Std_Speed | `MOV(0,…)` → `MOV(500,…)` in an unscheduled program | SF-03 unknown (V3 not-scheduled) | in review |
| | CA-0006 Alarm counter rollover limit | standard alarm rung | all not affected | draft |

Also in the base state, all SYNTHETIC and made through the API as a person would:

- **Comments with mentions.** The author asks the reviewer about CA-0001 and the reviewer
  asks the author about CA-0004, so each has one unread notification.
- **Releases.** The reviewer records the test results (each suggested test passed, with a
  SYNTHETIC report reference; CA-0002 has no suggested test, so a functional test FT-01 is
  entered), the release manager creates release 7.2 (press line, CA-0002) and 1.4 (robot
  cell, CA-0003) with typed SYNTHETIC vendor signatures and an identification manifest, and
  assigns serial numbers P7-0101..P7-0103 and GLX-0007, GLX-0008. Each pack is downloaded
  right after its release was created and checked with `logicproof verify-pack` (the
  capture fails otherwise); the demo shows that result.

There are four demo accounts, and any password is accepted:

- `reviewer` (Demo Reviewer): Safety approver. The demo starts signed in as this account,
  on the Press line 7 analysis list.
- `author` (Demo Author): Author and Safety approver. Holding both roles shows the
  four-eyes refusal.
- `release` (Demo Release Manager): Release manager (release and serial-number forms).
- `admin` (Demo Admin): administrator (users, audit log export).

The reviewer set her own password during the capture, because of four-eyes rule F-05.

## Pages covered

Every page and call of the web app is answered from the capture: sign-in, dashboard,
projects, project, analysis (findings, dispositions, comments, review panel, signed record),
traceability graph of every safety function of every analysis, rendered changes (EN and DE)
with the report downloads, releases (releases, candidates and recorded tests, the forms),
serial numbers and the serial timeline, notifications, account, users and the audit log
export, single sign-on info (off) and the re-authentication status. `test-demo.cjs` fails if
the shim is asked for an API it has no capture of (`window.__LP_DEMO_MISSES__`) or a page
shows "This function is not available on the server".

## What the shim simulates

`shim/demo-shim.js` replaces `window.fetch` for `/api/` paths only. It answers from
`window.__LP_DEMO__` and keeps its state in memory; a reload starts over. The state is the
signed-in account, the captured state ("variant") of each analysis and the notifications
marked read. The shim computes no hash and signs nothing: every hash, signature and audit
number shown comes from the capture.

**Scenarios (replayed writes).** For each write below, the capture restored the base data
folder, restarted the server, did the write for real and captured the analysis again (detail,
rendered changes, every download). The shim replays exactly that response when the visitor
does the same write from the same state:

- **Send to review** (author, CA-0006) and **approve** (reviewer, every analysis in review,
  also after a replayed comment). Approval needs a reason, the statement and a password, as
  in the real app; the shim also refuses when the dispositions changed since the page was
  loaded (`dispositions.changed`, compared with the captured hash). The signed approval
  carries the capture's prepared reason; a note says so.
- **Comment** (reviewer, on the first two findings of CA-0001, CA-0004 and CA-0005). The
  comment shown has the capture's prepared text (no mention); a note says so.
- **Disposition change** (reviewer, the same findings, each other allowed kind). The
  justification shown is the capture's prepared one; a note says so. The four-eyes rule
  then blocks the reviewer's approval (`four-eyes.disposition`), as captured.
- **Notifications marked read.** Only the read flag changes; the shim keeps it.
- **Own password change.** The demo answers 204 and stores nothing.

**Refusals.** These come from the captured `actions` of the analysis, for example
`four-eyes.author` (403) or `workflow.status` (409), and from the input rules (reason,
statement, justification, empty comment).

**Lists.** The project, projects, dashboard and releases responses are patched to match the
current states (a change the visitor approved appears as a release candidate, with the
candidate row captured after its approval).

**Not simulated.** Run analysis, users, projects, roles, reject, send back, record test
results, create release, assign serial numbers, and comments or dispositions other than the
ones above answer `501 demo.not-simulated`. The demo shows a note that the on-premises
server is needed. They would create new evidence (hashes, signatures, audit entries) that
the demo does not fake.

**Downloads.** A download link opens the file the server produced during the capture in a
viewer dialog: the HTML report (EN, DE), the JSON and SARIF reports, the signed record and
approval, the result, the public key and the administrator's audit log export. The file is
served from `files/` (same origin) in a frame with an empty `sandbox` (no scripts), the dialog
shows its SHA-256, and nothing is downloaded. The evidence pack (`.tar`) is not part of the
demo: its link shows a note with the pack id and the `logicproof verify-pack` result from the
capture.

**Notice bar.** A bar above the app reads: "Demo with synthetic data. No server: actions are
simulated in your browser. LogicProof flags and explains; a person reviews the evidence."
It follows the app's EN/DE switch (`<html lang>`) and its light/dark theme (design tokens).

## Data hygiene

`capture.py` checks every capture and fails if any of these is broken:

- **Host paths.** Absolute paths of the build machine (the work folder, the repository,
  `$HOME`) are replaced with `/srv/logicproof/inputs` in `demo-data.js`. The build fails if
  any `/tmp`, `/home` or `/root` path is left. Download files are kept byte for byte (their
  hashes are evidence): a host path in one fails the build.
- **Keys.** No private key material is allowed in the data or in a file. The data is
  checked for the PEM marker and for the key body. The server public key is included.
- **Passwords.** No capture password is allowed.
- **CSRF tokens.** They are replaced with `demo`.
- **Names.** People are the demo accounts only. Register owners in the fixtures are
  placeholders ("Safety engineer A", "SYNTHETIC holdout2 evaluator") and do not appear in API
  responses.

## Public deployment (Vercel)

The demo is deployed as a static site at <https://logicproof-demo.vercel.app> (first
deployed 2026-12-16; SYNTHETIC data only, no backend, `noindex`). `vercel.json` (copied into
the build by `assemble.py`) sends the strict CSP of `index.html` as an HTTP header, plus
`frame-ancestors 'none'`, `nosniff`, `no-referrer` and `X-Robots-Tag: noindex`, for every
path except `files/`. The captured files get their own header: the HTML report's own CSP
(`default-src 'none'; style-src 'unsafe-inline'; img-src data:`, its one inline `<style>`
needs it) with `frame-ancestors 'self'`, so the viewer can frame them. The first rule uses
the source pattern `/:path((?!files/).*)`; Vercel documents this negative-lookahead form for
`source` (<https://vercel.com/docs/project-configuration/vercel-json>, redirects example,
accessed 2026-12-16). That the two header rules do not overlap on Vercel is UNVERIFIED until
the next deployment: check that `/files/<name>.html` is served with the second CSP and opens
in the viewer. To redeploy after `build-demo.sh`:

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
- **Journey** (screenshots `01`..`23`): start page, sign-out, wrong and right sign-in,
  dashboard, notifications (mark read), projects, affected analysis with evidence path,
  traceability graph, approval with re-authentication, signed record in the viewer,
  rendered changes, HTML and SARIF report in the viewer, releases with the pack note and
  the not-simulated test recording, serial timeline, replayed comment, replayed disposition
  change, every traceability graph and rendered-changes page of every analysis, unknown
  verdict (L5X), German and dark theme (analysis, signed record, trace, rendered changes,
  German report, releases, serial timeline), author send-to-review with the four-eyes
  explanation, release manager forms, admin users and the audit log export in the viewer.
- **Failures.** The test fails on any of these: a console error or warning (except
  Chromium's warning about the host's own sandbox flags), a CSP violation, a failed
  request, a request to another host, an HTTP error, a dialog or a download, an API call the
  demo has no capture of, or a page that says the function is not available on the server.

## Decisions (static demo)

- **D-1 Replay, never compute (2026-12-16).** Simulated writes replay responses the real
  server produced from the same state; the shim never builds a hash, signature or audit
  entry. Writes the capture did not record answer "not simulated" rather than showing
  invented evidence. Trade-off: a replayed comment, disposition or approval shows the
  capture's prepared text instead of what the visitor typed (a note says so).
- **D-2 Downloads in a viewer (2026-12-16).** The demo runs in sandboxed iframes without
  `allow-downloads` or `allow-popups`, and a `blob:` document would inherit the app's CSP
  (the report's inline style would be blocked). The captured files are therefore static
  same-origin files shown in a sandboxed frame inside a dialog, unchanged byte for byte.
  The pack (`.tar`) cannot be shown and is replaced by its offline verification result.
- **D-3 States as variants (2026-12-16).** Each analysis state is named by the path of
  writes from the start (`in-review>c0>approve`); scenarios restore the server's kept data
  folder, so each variant is what the server answers after exactly those writes. Audit
  sequence numbers of different variants can overlap, because each scenario starts from
  the same base.

This page is decision support material: LogicProof flags and explains; a qualified person
reviews the evidence and decides.
