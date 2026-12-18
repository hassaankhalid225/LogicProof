# lp-pack design notes

The v1 release evidence pack (PRD J5, FR-061..FR-069, §8.2; master prompt §11; ARCHITECTURE
§12.5; ADR-0040). `build_pack` turns a recorded release into a set of files with a signed
manifest. `lp_evidence::pack::verify_pack` checks the result offline. This crate reads no clock, no
environment and no file; the CLI (`logicproof pack`) and the server (`services/api/src/release.rs`)
gather the inputs.

User guide: `docs/user-guide/release-pack.md`.

## Specification

| Id | Rule | Tests |
|---|---|---|
| PK-01 | **Model** (`model.rs`). `ReleaseDef` (`logicproof.release/1`): release id and label, project, manufacturer, machine type, language (`en`/`de`), release time and person, export method (`user-export`, `agent`, `git-commit`), engineering tool, vendor signatures (each with who confirmed it and when), safety-printout hash, identification items (`program`, `block`, `library`, `firmware`; optional signature and export file), components, previous release (EP-03), audit anchor, retention years. `TestRecord` (`logicproof.test-record/1`) binds the entered test results to one change record by its `record_hash`. `SerialEvent` is one logged assignment. Every text field is bounded (200/2000 characters, no control characters); `problems()` lists every violation at once. | `malformed_input_is_invalid`, `each_precondition_is_checked` |
| PK-02 | **Preconditions (FR-062).** `preconditions()` returns every missing item, never only the first. A pack is refused unless: every change record verifies with a trusted key (`record_keys` or the pack key); it is approved, either by its own decision (CLI records) or by a signed approval statement that verifies against it (server); its analysis result belongs to it (impact hash); tests are recorded, bound to that record, acceptance steps confirmed, no test `failed`, and every test the analysis suggests has an entry (`not-run` needs a note); the changes form one chain from the previous release's final snapshot to the final version; every identification file is in the final version; the register matches the record; at least one vendor signature and one identification item are entered; the logic archive is not empty and not larger than 512 MiB. The pack is never built from an incomplete input. | `release_is_refused_with_the_list_of_missing_items`, `each_precondition_is_checked` |
| PK-03 | **Elements** (`elements.rs`). One builder per PRD §8.2 element: EP-01 header (pack and release identifiers, serial numbers, language, PDF reason), EP-02 input inventory, EP-03 baseline, EP-04 register snapshot (plus the register file as used), EP-05 change set (the signed records), EP-06 impact (per change: the `lp-report` JSON and HTML report, EP-06 summary), EP-07 revalidation scope and the recorded test references, EP-08 rule checks, EP-09 coverage and limitations (lp-report L1..L16 plus the pack's own), EP-10 dispositions, reviews and approvals (signed approval statements, the server's review history), EP-11 identification manifest (JSON, text) and CycloneDX list, EP-12 serial assignments, EP-13 reproducibility, EP-14 annex, EP-15 anchor (audit-log head of the release entry, keys), EP-17 programming-logic archive. EP-16 (field reconciliation) and EP-18 (manual text blocks, Could) are not produced in v1; EP-01 says so. Every JSON element file is canonical JSON (`logicproof.pack-element/1`). Every page is in the release language and carries no data the JSON lacks. | `pack_has_every_element_and_verifies_offline`, `manifest_lists_kinds_and_change_ids` |
| PK-04 | **Pack id.** `lp-pack-` + the first 20 hex digits of the SHA-256 of the canonical pack input (`logicproof.release-pack-input/2`): tool version, release definition, per change the hashes of record, approval, result, tests and review history (SHA-256 of the canonical JSON `logicproof.review-history/1` from `review_history_value()`: every field of the server's `Workflow`, absent optional fields as `null`), register hash, the release's serial events, logic source and logic file hashes. Any input change gives another id. | `every_input_change_changes_the_pack_id`, `review_history_is_hashed_in_canonical_form` |
| PK-05 | **HTML pages** (`html.rs`). One self-contained file per page: inline CSS, no script, no external resource (a CSP meta element blocks loads), no hyperlink out of the pack, tables with captions and header scopes, print styles for A4. All visible text from `locales/{en,de}/release.ftl`. | `pages_are_self_contained_and_say_pdf_is_not_available`, `german_pack_uses_german_pages` |
| PK-06 | **No PDF** (ADR-0035, L-46). EP-01 and the cover page state why and that the pages can be printed. No PDF file is faked. | `pages_are_self_contained_and_say_pdf_is_not_available` |
| PK-07 | **Archive** (`tar.rs`). Deterministic POSIX ustar: one entry per file below `<pack_id>/`, sorted, mode 0644, uid/gid 0, empty names, the release time as modification time, no directory entries. The reader accepts only that form and refuses links, devices, extended headers, absolute or `..` paths, duplicates, more than one top folder and oversize entries. | `tar::tests::roundtrip_and_determinism`, `tar::tests::hostile_archives_are_refused`, `pack_is_deterministic_and_the_archive_round_trips` |
| PK-08 | **CycloneDX 1.6** (`cyclonedx.rs`, FR-068). The identification items and entered components, each with version and SHA-256 where known; the scope ("safety-relevant software in this project only") is stated in `metadata.properties`, in the description and as `compositions[0].aggregate = "incomplete"`. No `serialNumber`, `metadata.timestamp` = release time, so the document is deterministic. Validated against the vendored schema (`schemas/cyclonedx/1.6/`) when Python `jsonschema` is installed. | `sbom_validates_against_cyclonedx_1_6`, `identification_and_sbom_carry_the_export_hash` |
| PK-09 | **Annex** (`annex.rs`, EP-14). Only quotes verified in `docs/research/01-regulation.md` §B1/§B4 or reused from `lp_report::regulation`; GS-IFA-M25 items and Annex IV Part A (b)(ii) are cited by number only. A role line and a "still with the manufacturer" line per row; quotes are never translated. | `annex::tests::every_quote_is_verbatim_in_the_research_file_or_the_report` |
| PK-10 | **Determinism.** The same input and key give byte-identical files and archive. Every time inside the pack is a recorded event time (release, approval, tests, serial assignment); the crate reads no clock. Maps are `BTreeMap`; lists keep the entered order. | `pack_is_deterministic_and_the_archive_round_trips`, `golden_pack` |
| PK-11 | **Golden test.** `golden_pack` fixes the pack id and a hash over every file this crate writes itself (the change reports from `lp-report`, the manifest and its signature are left out, so a template change in `lp-report` does not hide a change here). A deliberate change updates the two constants. | `golden_pack` |
| PK-12 | **Tamper tests** (`tamper.rs`, FR-063). For every file of the golden pack: byte changes at the first and last 16 positions and 16 spread positions (files up to 48 bytes: every byte); truncation, extension, removal, renaming, an added file; a wrong key and a manifest re-signed with another key. Each failure must name the element and path. A proptest (64 cases) flips random bytes in random files. One verification takes about 6 ms in a debug build, so every byte of every file (about 1.5 MB) is not tried; see residual risks. | `every_byte_change_is_named`, `truncation_extension_removal_and_renaming_are_named`, `wrong_key_and_resigned_manifest_fail`, property `any_byte_change_is_detected` |
| PK-13 | **Reading aids.** `VERIFY.md` (how to check the pack, in the release language) and `SHA256SUMS` (`sha256sum -c` format) are listed in the manifest under element `pack`. `VERIFY.md` also gives the manual signature check with OpenSSL (`elements::OPENSSL_CHECK`; DSSE PAE per https://github.com/secure-systems-lab/dsse/blob/master/protocol.md, accessed 2026-12-16; Ed25519 via `openssl pkeyutl -rawin`; then the signed subjects against the files, and no extra files). The test runs the block exactly as written in the generated `VERIFY.md` (skipped with a printed reason when `openssl` 3, `jq`, `base64`, `sha256sum` or `sh` is missing). | `verify_md_and_sums_cover_the_files`, `verify_md_openssl_commands_check_the_signature` |
| PK-14 | **Previous release** (EP-03). `previous_of()` reads a verified pack and returns release id, pack id, manifest SHA-256, final snapshot and signatures; the next release's chain check starts from that snapshot. | `previous_release_is_read_back_from_a_pack` |
| PK-15 | **Serial mapping** (`serials.rs`, FR-064). A specification lists serials separated by commas, semicolons, spaces or new lines, and ranges `P-0098..P-0102` (same prefix and number width, at most 10 000 serials per range); the result is sorted and unique; serials are `[A-Za-z0-9._/-]`, at most 64 characters. Events are ordered by their audit sequence number; the assignment in force for a serial is its latest event. `reassigned()` names every serial that would move from another release (the caller then requires a reason); `timeline()` gives every event of a serial with `current` and `moved_from` (J6). EP-12 lists the events of the release. | `serials::tests::lists_and_ranges`, `serials::tests::reassignment_and_timeline` |
| PK-16 | **Published element schemas** (`schemas/evidence/`, 2026-12-16). One JSON Schema (draft 2020-12) per JSON element file lp-pack writes (EP-01..EP-13, EP-15, EP-17; `logicproof.pack-element-1.<EP>.schema.json`), and `index.json` mapping each element path to its schema and naming where the other files are covered (CycloneDX list: `schemas/cyclonedx/1.6`; change reports: `schemas/report/report-1.schema.json`; DSSE envelopes and manifest: `logicproof verify-pack`; register source: the customer's file as given). The pack's own fields are typed strictly (`additionalProperties: false`, hash patterns, enums); documents of other components embedded as they are (diff, impact functions, revalidation scope, rule checks, dispositions, record binding) are typed as object/array/null with a pointer to their owner. Checked with Python `jsonschema` (as PK-08) on the golden pack and two variants (following release with EP-03 naming the previous pack; German server pack without optional entries); negative cases (bad hash, unknown field, missing field, wrong constant, mixed EP-03 variants) must be refused. | `element_files_validate_against_published_schemas` |

## Decisions

- **Separate test record, unchanged review status.** Recorded tests are a `TestRecord` bound to
  the record hash, not a new review status. The four-eyes workflow, its signed records and
  their verifiers stay as they are.
- **Logic archive by source.** `logicproof pack` reads the final export folder and draws every
  LAD/FBD network as SVG with `lp-render` (`cli-rendered`). The server parses no vendor files
  (ADR-0029); since ADR-0047 its packs carry the export files as they are plus the same
  drawings, made by `lp-analyzer render` in the sandboxed worker (`server-rendered`). Releases
  made before ADR-0047 keep `server-exports` (export files only) and rebuild byte for byte.
  `server-rendered` is an added value of the EP-09 `logic_source` and EP-17 `source` enums
  of `logicproof.pack-element/1` (additive: every earlier pack still validates).
- **The pack key is the signing key of the producer** (the server key or the CLI `--key`). The
  verifier must get the public key from another source; `VERIFY.md` says so.
- **Pack id and review history** (changed 2026-12-16). Up to `release-pack-input/1` the
  server's review history entered the pack id through the SHA-256 of its Rust `Debug` form,
  which is not a published format. From `release-pack-input/2` it is the SHA-256 of the
  canonical JSON `logicproof.review-history/1` (RFC 8785 via `lp-canon`). Consequences:
  - Pack ids change: a pack rebuilt from the same input by this version has another id than
    one built before (the golden pack id was re-blessed deliberately: `lp-pack-6e9538bff50efe84425d`
    → `lp-pack-a75e8b64180f575e6d49`, unchanged since; the own-files hash changed again when
    `VERIFY.md` gained the OpenSSL check; the golden fixture now carries a review history on
    change 2, so the canonical form is covered by `golden_pack`).
  - Verifiers are unaffected: `lp_evidence::pack::verify_pack` never recomputes the pack id. It
    checks the DSSE signature, that the signed statement's subjects are the manifest plus every
    listed file, the per-file SHA-256 and size, and that the pack and release ids of the
    manifest and the statement agree and are well-formed. How the id was derived is not
    checked, so packs built before the change keep verifying; no verifier code changed.
  - EP-03 of a following release names the previous pack by the id recorded at release time
    (`Release.pack_id` on the server), so recorded chains are unaffected. A server download
    of an old release rebuilds the pack and shows the new id; that was already so whenever
    serial numbers were added (see residual risks).

- **Graph size settings (ADR-0060).** The EP-06 summary of a change carries `limits` only
  when the impact report has it (lp-impact IM-29), i.e. when the analysis ran with settings
  other than the defaults; additive and absent in every earlier pack, so packs of default
  analyses rebuild byte for byte.

## Residual risks

- Tamper tests sample positions; they do not flip every byte. The verifier's logic is
  per-file SHA-256 and size, so a sampled byte stands for its file, but it is not exhaustive.
- A server pack built for download includes the serial assignments made since the release, so
  its pack id changes as serial numbers are added. The pack id and manifest hash recorded at
  release time are what the next release names in EP-03.
