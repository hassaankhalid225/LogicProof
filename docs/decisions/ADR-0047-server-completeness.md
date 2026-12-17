# ADR-0047: Server completeness: OpenAPI document, drawings in server packs, F-6 audit entries

- **Status:** Proposed (server completeness agent, 2026-12-16; lead to accept)
- **Date:** 2026-12-16
- **Deciders:** lead; proposed by the server completeness agent
- **Related:** ADR-0029 (server parses no vendor file; sandboxed analyzer), ADR-0040 (release
  evidence pack), ADR-0044 (PostgreSQL store, follow-up F-6), ADR-0045 (trace performance,
  follow-ups), ADR-0039 (traceability graph); `services/api/DESIGN_NOTES.md` API-03, API-20,
  API-21; `crates/lp-analyzer/DESIGN_NOTES.md` AZ-12; `crates/lp-pack/DESIGN_NOTES.md`;
  `crates/lp-evidence/DESIGN_NOTES.md`; `docs/user-guide/{api,release-pack,postgresql-store}.md`

## Context

Four gaps remained in lp-server after ADR-0044 and ADR-0045:

1. The HTTP API had no machine-readable description. Integrators and reviewers had to read
   Rust types (`lp-api-types`) and handler code to learn routes, bodies and error codes.
2. ADR-0044 follow-up F-6: `lp-server store-import` and PostgreSQL schema migrations changed
   the store without an audit entry. A checkpoint log line on PostgreSQL also named the
   file-store procedure, not the export command.
3. Release packs built by lp-server had no LAD/FBD drawings (EP-17 "logic archive" held only
   the export files, `source: "server-exports"`). Packs built by `logicproof pack` had them.
   The server cannot draw in its own process, because it parses no vendor file (ADR-0029).
4. ADR-0045 follow-ups: no test served a stored `logicproof.trace/1` result from both
   stores, and no end-to-end test showed the truncated-graph note (display cap) in EN and DE.

## Decisions

### 1. OpenAPI 3.1 document, hand-written, checked by tests

- **Location:** `services/api/openapi.json` (next to the server and its test), not
  `schemas/openapi/` (still a placeholder). JSON, so the test reads it without a YAML parser.
- **Hand-written** from the wire types, not generated. A generator (`utoipa` or similar)
  would add derive macros to every wire type and new dependencies that `just deny` would
  have to admit. We did not widen the allow-list. The checks below keep the document honest.
- **Content:** every route under `/api/v1` and `/healthz`: methods, path and query
  parameters, request bodies, response bodies (closed schemas, `additionalProperties:
  false` where the Rust type is closed), download content types, the security schemes
  (`lp_session` cookie, `__Host-lp_session` behind TLS, `X-CSRF-Token` header), and the
  stable problem codes: a catalogue `x-problem-codes` (code → HTTP statuses and description)
  and, per operation, the codes it can return.
- **Checks** (`services/api/tests/openapi.rs`, 4 tests):
  1. the document is OpenAPI 3.1.x, every `$ref` resolves, every component schema is used,
     operations name only defined security schemes;
  2. the set of paths equals the router's (`api::Routes` records each path as it is
     registered; `testing::route_paths()`), and for every path the methods equal the `Allow`
     header of the router's `405` answer to `TRACE`;
  3. every problem code the server can send is catalogued: literal codes in
     `problem(StatusCode::…, "…")` calls, the `fn code` tables of `lp-workflow` and the path
     and analysis errors, the analyzer refusal codes (`lp_spool::output::REFUSAL_CODES`) and
     `host.not-allowed`; and every catalogued code occurs as a string literal in the server
     or spool sources; every per-operation code has a matching response;
  4. a real journey on a file store (login, projects, analysis job, review, approval, tests,
     release, pack, audit, users, SSO admin listing, …) validates 44 JSON responses against
     the operation's schema with Python `jsonschema` (Draft 2020-12, `referencing` registry).
     When `python3`, `jsonschema` or `referencing` is missing, the test prints the reason and
     skips only this part.
- **Routes wrapper:** `api::Routes { router, paths }` replaces the bare `Router` in the
  `routes()` functions of `review.rs`, `release.rs`, `sso.rs` and `trace.rs`. Behaviour is
  unchanged.
- **Compatibility rule (documented in the `info` block and the guide):** within v1 only
  additions. Requests with unknown members are refused (`deny_unknown_fields`), and
  malformed JSON gets the framework's plain-text 400/415/422, not a problem document. The
  document says so.
- **Guide:** `docs/user-guide/api.md` (base address, cookie + CSRF, jobs, problem
  documents, downloads, versions). It adds no network call.

### 2. F-6: audit entries for store import and migrations

- Two new audit action codes in `lp_evidence::audit::ACTIONS` (now 31): `store-import` and
  `store-migration`. Older logs stay valid (the list only grows).
- `store-import` (PostgreSQL): after the verbatim copy of the file store's chain, one
  `store-import` entry (actor: local operator, channel offline; source head seq and hash,
  number of entries, SHA-256 of the imported state) and one `store-migration` entry per
  applied schema migration; then the log is sealed at the new head and a signed checkpoint
  is written (`ImportReport.audit_added`). The hash chain continues from the imported head,
  so `logicproof audit verify` covers the import.
- Migrations: each `store-migration` entry names the migration version, name, SHA-256 of
  its SQL (the value `lp_schema_migrations` records) and the time the database applied it.
  Migrations not yet named in the log are audited at the next server start or offline
  command, inside the critical section, so each is recorded once.
- The `StoreBackend` trait has a `store_events` method; the file store owes no entry and
  opens byte for byte as before.
- On PostgreSQL the checkpoint log line no longer names `<audit.log>`. It says to export the
  log first (web app audit export, `GET /api/v1/audit/export`, or `psql`) and then run
  `logicproof audit verify <exported file> --expect-head <seq>:<hash>`.

### 3. LAD/FBD drawings in server-built packs: a sandboxed render job

- **Where the drawing runs:** in `lp-analyzer render <job>`, a new subcommand of the
  sandboxed worker, with the same sandbox and limits as an analysis and an analyzer slot
  (`analyzer.max_parallel`). The server still parses no vendor file (ADR-0029). No cache.
- **Job and output** (new spool schemas, canonical, strict):
  `logicproof.analyzer-render-job/1` (tool version; the tree of exactly the files the
  release checked against the signed change record; the hints blob the record binds;
  `lang` `en`|`de`) and `logicproof.analyzer-drawings/1` (job hash, `render_version`,
  sandbox report, files read with SHA-256, drawings `{origin, svg}`). New refusal code
  `render.failed` (`REFUSAL_CODES` now 9).
- **Same bytes as the CLI:** the worker runs the loop of `logicproof pack` (`logic_of`:
  `ingest_inventory` with hints, `lp_render::render_network` per `Graph` network), so for the
  same files, hints and language the drawings are byte-identical to the CLI's
  (`crates/lp-analyzer/tests/render.rs`).
- **Server check before use:** `lp_spool::render::read_drawings` (one file, size cap,
  canonical, schema, job hash, sandbox report, files read ⊆ job files with the same blob
  ids; `Analyzer::render` also requires files read = files given) and `check_svg`, an
  allow-list of exactly the elements and attributes `lp-render` writes (no comments,
  processing instructions, doctype, CDATA, `href`, `style`, event handlers, `url(`,
  `javascript:`; only predefined entities and decimal references). All `lp-render` golden
  SVGs pass it.
- **Failure:** any failure is `500 release.drawings` with the analyzer's code; the release
  is not recorded. We prefer a visible failure to a pack that silently lacks drawings.
- **Pack schema:** `LogicSource::ServerRendered` (`"server-rendered"`) is a new value of the
  EP-17 `source` and EP-09 `logic_source` enums inside `logicproof.pack-element/1`. This is
  an additive enum value: verifiers that predate it would refuse a pack that uses it, but no
  such verifier was released, and all older values stay valid. **The lead should confirm
  that additive enum values do not need `pack-element/2`.** The EN/DE Fluent message
  `pack-logic-server-rendered` names the source in the pack.
- **Stored releases:** `Release.logic_source` and `StoredLogic.kind` are new optional
  members (skipped when absent). Releases stored before this change have neither and are
  rebuilt byte-identically as `server-exports` (unit test
  `releases_without_drawings_keep_their_stored_form`). Only new releases contain drawings,
  so only their pack ids differ from what the old code would have produced.
- No `ANALYSIS_VERSION` change: analysis output is unchanged.

### 4. ADR-0045 follow-ups (tests only)

- `services/api/tests/store.rs`: a stored `logicproof.trace/1` result is served by
  `GET …/trace/{sf}` from the file store and from PostgreSQL (the PostgreSQL test runs with
  `LP_TEST_PG_URL`, else skips with a reason).
- `tests/e2e/trace-cap.spec.ts`: a generated wide project (300 tags, 309 graph nodes > the
  250-node display cap) shows the truncated-graph note in EN and DE, the shown nodes equal
  the API answer, the affected safety function stays visible, and axe finds no violations.

## Consequences

- Integrators get a checked contract; a route, method or problem code added without updating
  `openapi.json` fails `cargo test`. Response bodies are validated only along the journey;
  error bodies and rarely used members are checked by schema review, not by data.
- Server packs now contain the same drawings as CLI packs. A release costs one extra
  analyzer run (time and memory like an ingest of the final version).
- The audit log now records every change to the store, including imports and migrations.

## Alternatives considered

- **Generate OpenAPI with `utoipa`/`aide`:** less drift by construction, but new
  dependencies and derive macros on every wire type, and the problem codes would still be
  hand-listed. Rejected for now; revisit if the hand-written document becomes a burden.
- **YAML document:** easier to read, but needs a YAML parser in the test. Rejected.
- **Draw in the server process:** breaks ADR-0029 (no vendor parsing in the server).
- **Ship packs without drawings when drawing fails:** hides a gap in the evidence. Rejected.
- **New `pack-element/2` for the enum value:** cleaner versioning, but every element schema
  would change for one value. Proposed as an option for the lead (see above).

## UNVERIFIED

- None of the decisions rests on an external source. The statement that `utoipa` would pull
  in dependencies outside the allow-list was not checked with `just deny` (UNVERIFIED).

## Open questions

1. Additive enum value `server-rendered` within `pack-element/1`, or a new version? (lead)
2. Drawing output for large projects: `drawings.json` is bounded by `max_output_mib` (the
   analysis limit). A very large program could exceed it and fail the release. Measure on
   S-03-size inputs before the pilot.
3. Mark ADR-0044 F-6 as done (lead; this ADR does not edit ADR-0044).
4. The `logicproof audit --help` action list (`crates/lp-cli/src/evidence.rs`) does not name
   `store-import` and `store-migration` (nor some older actions). Not changed here because
   the CLI help text belongs to the CLI localisation work (ADR-0048).

## Lead decisions on the open questions (2026-12-16, founder's delegation, ADR-0021)

1. **`server-rendered` as an additive enum value inside `pack-element/1`: accepted, once.** The
   element schemas were first published on the same day and no pack has left a test system,
   so no verifier in the field can reject it. From the first pilot release on, the published
   element schemas are frozen: any new enum value or member is a new element version
   (`pack-element/2`), and verifiers keep accepting every earlier one.
2. **`drawings.json` against `max_output_mib`:** measure on S-03 inputs (600 and 2,000
   POUs) before the first pilot; until then a release that hits the cap fails with
   `500 release.drawings` and records nothing, which is the safe direction. Follow-up.
3. **ADR-0044 F-6:** marked done there.
4. **Stale action list in `logicproof audit --help`:** fixed by the lead after the merge, with a
   test that compares the EN and DE lists with `lp_evidence::audit::ACTIONS`.

### Measured (2026-12-17, follow-up to open question 2)

Measured in ADR-0053 with release builds on copies of the S-03 SYNTHETIC inputs:

- S-03 as generated (600 modules / 2,000 POUs) has **no LAD/FBD network** (ST/SCL and an SD
  program in SCL only): `drawings.json` is 63,496 B / 203,912 B (files list only), 223 / 685 MiB
  peak RSS, 1 / 3 s CPU.
- With one SYNTHETIC LAD block per module (10 rungs of 8 contacts each): 6,000 drawings →
  26.3 MiB (5.1 % of the 512 MiB default), 1.18 GiB peak RSS; 20,000 drawings → 87.7 MiB
  (17.1 %), 3.87 GiB peak RSS, 652–851 s CPU.
- About 940 + 460 × (rung elements) bytes per network; the cap would be reached near 117,000
  networks of that size, but memory (default 8 GiB) stops the job first, at roughly
  200–250 MiB of drawings (extrapolated, UNVERIFIED for real projects).
- Before ADR-0053 a job over the cap died by `SIGXFSZ` (`analysis.crashed`); it now refuses
  with `render.too-large` and a message naming `analyzer.max_output_mib`. Packs under the cap
  are byte-identical (checked on all four inputs).
- Found on the way: SimaticML ingest is quadratic in the number of blocks
  (`lp_simaticml::read` clones the global scope per file); flagged in ADR-0053 for the
  analysis/intake owner.

## Residual risks

- The SVG allow-list trusts `lp-render`'s output shape. A future `lp-render` change that
  adds an element or attribute fails releases until `check_svg` is updated (tests catch it
  through the golden SVGs).
- The OpenAPI response check depends on Python `jsonschema` being installed where the tests
  run. Without it, only the structural checks run.
