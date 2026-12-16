# ADR-0040: Release evidence pack, recorded tests, serial mapping and retention

- **Status:** Accepted (v1 build-out, release evidence pack work package)
- **Date:** 2026-12-16
- **Deciders:** release-evidence-pack agent, under the founder's delegation of v1 build-out
  decisions (ADR-0021). Items marked "open" below need the founder's or counsel's answer.
- **Related:**
  - PRD J5, J6, FR-061 to FR-069, §8.2 (EP-01 to EP-18), §8.4, NFR-050; master prompt §11;
  - ARCHITECTURE §12.1, §12.4, §12.5;
  - ADR-0005 (content addressing), ADR-0009 (signing), ADR-0010 (audit log), ADR-0026 open
    condition 2, ADR-0029 (analyzer boundary), ADR-0034 (dispositions), ADR-0035 (reports,
    PDF deferred);
  - design notes `crates/lp-pack/DESIGN_NOTES.md` (PK-xx), `crates/lp-cas/DESIGN_NOTES.md`
    (CAS-xx), `crates/lp-evidence/DESIGN_NOTES.md` EV-26, `services/api/DESIGN_NOTES.md`
    API-20;
  - user guide `docs/user-guide/release-pack.md`.

## Context

Until now LogicProof produced one signed record per change. PRD J5 needs a **release**: the
changes since the last release, their approvals and recorded tests, the identification
manifest, a component list, the programming logic and the serial numbers that received it.
All of this must be in one pack whose every byte can be checked offline (FR-061, FR-063). A
release must be refused while something is missing (FR-062). Serial numbers map to releases
with a logged reason for every move (FR-064). Records are kept for the retention period and
never deleted through the product (FR-066). ADR-0026 open condition 2 lists "WORM retention
(≥ 5 years …, 10 years …), PDF/HTML pack" for v1. `lp-cas` was a documented skeleton.

## Decisions

1. **`lp-cas`: content-addressed store.**
   - The key is the plain SHA-256 of the uncompressed bytes.
   - Objects may be Zstandard-compressed at rest with `ruzstd` (MIT, pure Rust; passes
     `just deny` unchanged).
   - Writes are atomic (temporary file, `fsync`, rename, folder `fsync`).
   - Every read recomputes the key.
   - Links are refused everywhere. There is no delete.
   - `fsck` names corrupt, stray and leftover files.
   - It reads the layout `lp-server` already uses, so existing data folders stay valid
     (CAS-01 to CAS-10).
   - The server's object folder is **not** switched to `lp-cas` in this package; see
     Consequences.
2. **`lp-pack`: one builder, two producers.** `lp-pack` turns a recorded release into files.
   It reads no clock, environment or file. Two producers feed it:
   - **`logicproof pack`** reads a release specification (`logicproof.release-spec/1`). It
     signs with `--key` and draws LAD/FBD networks for the logic archive.
   - **The server** builds the same input from its stored state. It signs with the server key
     and carries the export files as they are, because the server parses no vendor files
     (ADR-0029).
3. **Elements as PRD §8.2 defines them**, EP-01 to EP-15 plus EP-17. EP-16 (field
   reconciliation) and EP-18 (manual text blocks, a Could) are not produced in v1, and EP-01
   says so.
   - Every element has a canonical JSON file (`logicproof.pack-element/1`).
   - Every element shown to people also has a self-contained HTML or text file in the release
     language (EN or DE, from `locales/*/release.ftl`).
   - The change reports in EP-06 are `lp-report` output.
   - The identification manifest (FR-067) comes as JSON, text and HTML.
   - The component list (FR-068) is CycloneDX 1.6. Its scope ("safety-relevant software in
     this project only") is stated three times, and it is validated against the vendored
     schema in `schemas/cyclonedx/1.6/`.
4. **Manifest and signature (FR-061).** `manifest.json` lists every file with its element,
   kind, size and plain SHA-256. `manifest.dsse.json` is a DSSE envelope over an in-toto
   Statement v1. Its subjects are the manifest and **every** listed file, so the signed
   statement covers every element directly.
   - The signed change records and approval statements inside the pack keep their own
     signatures.
   - `verify-pack` checks those too, with the keys the pack carries under `keys/`.
   - `VERIFY.md` and `SHA256SUMS` are reading aids listed in the manifest (element `pack`).
5. **Offline verification (FR-063)** is `lp_evidence::pack::verify_pack`, exposed as
   `logicproof verify-pack --pubkey <key> <folder|tar>`.
   - Every check names its element and file. A changed, removed, renamed or added byte fails
     a check named after it.
   - Folders with links are refused. Tar archives are read strictly: no links, devices,
     absolute or `..` paths, or duplicates.
   - The command is `verify-pack`, not `verify` as FR-063 words it, because `logicproof verify`
     already verifies change records with different arguments.
6. **Preconditions (FR-062)** are checked before anything is written. **Every** missing item
   is listed:
   - approved and verifiable records, and approvals where the server made them;
   - results bound to their records;
   - recorded tests: acceptance confirmed, none failed, every suggested test entered;
   - one chain of versions from the previous release to the final version;
   - unchanged final files and register;
   - at least one vendor signature and one identification item.

   CLI: exit 1. Server: `409 release.preconditions` with `violations`.
7. **Recorded tests are a separate signed-into-the-pack record**, `logicproof.test-record/1`,
   bound to the change record's hash. They are not a new review status.
   - The review workflow, its records and their verifiers are unchanged.
   - Safety reviewers and approvers record tests (new lp-auth permission `RecordTests`).
   - LogicProof records only where each result is documented. It never states that a test
     passed on its own authority.
8. **Serial mapping (FR-064)** is a list of logged events. The assignment in force is a
   serial's latest event.
   - A serial that would move from another release needs a reason, 10 to 2000 characters
     (`409 serial.reason-required` lists the serials).
   - Every assignment is an audit entry (`serial-assign`), and its sequence number orders the
     events.
   - The J6 timeline shows every event with `current` and `moved_from`.
   - Release managers assign serials (permission `Release`).
9. **Retention (FR-066).**
   - Each release stores its retention period: at least 5 years, default 10.
   - `DELETE` is always refused, and the attempt is logged (`retention`). The answer names
     the date within the period and points to the procedure after it.
   - The documented admin procedure is an **archive move**. An administrator, with a reason,
     writes the release-time pack to `<data>/archive/<release>/<pack id>.tar` and marks the
     release archived. The move is logged and nothing is removed.
   - Disposal after the period is the customer's records-management procedure.
   - Retention is a per-release value, not a server setting, so `Config` and its tests did
     not change.
10. **Determinism.**
    - The same input and key give byte-identical files and tar.
    - Every time in a pack is a recorded event time (release, approval, tests, serial
      assignment).
    - The pack id is `lp-pack-` + 20 hex digits of the SHA-256 of the canonical pack input.
    - The server rebuilds the pack on every download, so serial assignments made later
      appear in EP-12 and change the pack id. The pack id and manifest hash recorded at
      release time are what the next release names in EP-03.
    - Golden tests fix the pack id and the hash of every file `lp-pack` writes.
11. **Audit anchor (EP-15).** The server writes the `release` audit entry first. Its sequence
    number and entry hash go into the pack. CLI packs have no audit log and say so.
12. **PDF is not produced** (ADR-0035, L-46). The cover page and EP-01 state the reason. The
    HTML pages print to A4.
13. **Regulation mapping (EP-14)** uses only quotes verified in `docs/research/01-regulation.md`
    §B1/§B4 or reused from `lp-report`. A test checks each quote verbatim against those
    sources. GS-IFA-M25 items and Annex IV Part A (b)(ii) are cited **by number only**, because
    their wording was not verified (UNVERIFIED).
14. **Audit action codes** gain `test-record`, `serial-assign` and `retention`, for 22 codes
    (29 since ADR-0041 added the `sso.*` codes). ADR-0034's count of 19 predates them.

## Consequences

- A release manager can produce one pack per release that a third party can check offline
  with a public key obtained separately. Every refusal says what is missing.
- New routes, RBAC and audit entries in `lp-server`: `src/release.rs`, merged with one line.
  New Releases and Serial timeline pages in the web app, linked from the project page. Both
  have EN/DE text, captioned tables and labelled controls, and are checked by axe in the
  Playwright journey `release.spec.ts`.
- State gains `releases`, `serials`, `tests`. All are omitted when empty, so older state files
  re-serialise unchanged and the seal stays valid.
- Differences from ARCHITECTURE §12.5:
  - There are no `statements/` or `human/` folders: records go under `changes/` and pages
    next to their JSON.
  - Element JSON schemas are **not yet** published in `schemas/evidence/`.
  - `VERIFY.md` explains `verify-pack` and `SHA256SUMS` but not a hand-made DSSE check.
- **Not done in this package (open):**
  - Server objects still use the server's own store code. Switching to `lp-cas` needs a
    migration plan for data folders, its `tmp/` folder and the link checks.
  - No WORM storage integration. The archive move is a folder in the data directory.
  - Signed audit checkpoints at every release (ARCHITECTURE §12.4) are not added. The pack
    carries the head of the release entry instead.
  - Server packs have no LAD/FBD drawings. The CLI has them.
  - The release-time pack is stored. Later downloads are rebuilt, and the server key in use
    at download time signs them. After a key rotation, old packs downloaded again carry the
    new key.
  - The precondition list from the server is English text. The UI headings are EN/DE.

## Alternatives considered

- **A "tested" workflow status after "approved":** this would change the review state
  machine, its signed statements and their verifiers. A separate bound test record gives the
  same evidence without touching signed formats.
- **Signing only the manifest:** a single subject (the manifest) is enough cryptographically,
  but FR-061 asks for signed statements that cover every element. Listing every file as a
  subject makes that visible to any in-toto tool.
- **Freezing the pack at release time and adding serial assignments as separate signed
  files:** this would keep one pack id per release. It was rejected for v1 because EP-12 is
  part of the pack (PRD §8.2) and a frozen pack would show no serial numbers. The release-time
  pack is still kept, in the object store and in the archive.
- **Exhaustive per-byte tamper tests:** about 1.5 M verifications at about 6 ms each in a debug
  build is too slow for CI. The tests sample positions per file and add a property test
  (PK-12).

## Sources

- CycloneDX 1.6 JSON schema, https://github.com/CycloneDX/specification/tree/1.6/schema
  (Apache-2.0; accessed 2026-12-16). Copies and SHA-256 values are in
  `schemas/cyclonedx/1.6/README.md`.
- in-toto Statement v1 and DSSE: as used since ADR-0009. No new claims are made here.
- Regulation (EU) 2023/1230 and the Commission guide chapter: quotes and URLs as in
  `crates/lp-pack/src/annex.rs` (research/01, accessed 2026-12-15).
