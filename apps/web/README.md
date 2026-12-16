# LogicProof web app

React + TypeScript + Vite single-page app served by `lp-server` from the same origin. No CDN,
no web fonts or scripts from other hosts, no telemetry; strict CSP (`index.html`).

Screens (M7 first slice): sign in; projects (create: Admin); project with its change analyses
and the "New change analysis" form (server-side paths); change analysis with per-safety-
function verdicts (glyph + text + colour, Unknown first), qualifiers, rule, evidence path,
unchanged-but-affected, changed-but-not-called, incompleteness, suggested re-tests, all
changes, history, review actions, and the signed record download with a verify command.
English and German (Fluent, `locales/{en,de}/web.ftl`, shared with the Rust crates).

Design decisions: [`DESIGN_NOTES.md`](DESIGN_NOTES.md). Server: [`services/api`](../../services/api/README.md).

## Development

```sh
just web-install
lp-server serve --config <config.json>   # on 127.0.0.1:8080, see services/api/README.md
just web-dev                             # Vite on :5173, /api proxied to 127.0.0.1:8080
```

Checks: `just web-lint`, `just web-typecheck`, `just web-test` (Vitest + Testing Library),
`just web-build`, `just web-licenses`. Browser journey and axe checks: `just e2e`
([`tests/e2e`](../../tests/e2e/README.md)).
