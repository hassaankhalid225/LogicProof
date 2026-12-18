# Release evidence pack

A **release** groups the approved changes since the previous release into one **evidence
pack**. The pack holds:

- the signed change records and impact reports;
- the approvals and the test results your team recorded;
- the identification manifest and a CycloneDX component list;
- the serial numbers of the machines that received the release;
- an archive of the programming logic.

A signed manifest covers every file, and anyone can check the pack offline.

The pack is evidence for your own change and acceptance process. LogicProof flags which
safety functions a change may touch and suggests a test scope. The people named in the pack
made the decisions, ran the tests and confirmed the vendor signatures. The pack is not an
acceptance or a certification. It does not replace the vendor's acceptance steps, the safety
printout or your own assessment.

Background: PRD J5 and J6, FR-061 to FR-069, PRD §8.2 (elements); ADR-0040.

## What a pack contains

| Element | Files | Content |
|---|---|---|
| EP-01 Header | `elements/EP-01-header.json`, `EP-01-cover.<lang>.html` | Pack and release ids, manufacturer, machine type, project, serial numbers, language, why there is no PDF |
| EP-02 Input inventory | `EP-02-inputs.*` | SHA-256 of every analysed file, export method, engineering tool, vendor signatures (who confirmed them), printout hash |
| EP-03 Baseline | `EP-03-baseline.json` | Previous release: pack id, manifest hash, final snapshot, signatures |
| EP-04 Register snapshot | `EP-04-register.*` | The safety-function register as used, and the file itself |
| EP-05 Change set | `EP-05-changes.*`, `changes/<id>.record.dsse.json` | Signed change records |
| EP-06 Impact | `EP-06-impact.*`, `changes/<id>.report.json`, `.report.<lang>.html` | Per change, the impact report (see [reports.md](reports.md)) |
| EP-07 Revalidation and tests | `EP-07-revalidation.*` | Suggested tests, and the recorded test results with who entered them |
| EP-08 Rule checks | `EP-08-rules.*` | Rule-check findings and dispositions, if the analysis ran them |
| EP-09 Coverage and limits | `EP-09-coverage.*` | What the analysis could not see; limitations L1 to L16 |
| EP-10 Reviews and approvals | `EP-10-approvals.*`, `changes/<id>.approval.dsse.json` | Who decided, roles, policy, times, reasons, signed approval statements, review history |
| EP-11 Identification + components | `EP-11-identification.*`, `EP-11-sbom.cdx.json` | Text and JSON for the machine's identification display or export file; CycloneDX 1.6 list (scope: safety-relevant software in this project only) |
| EP-12 Serial numbers | `EP-12-serials.*` | Which serial numbers received the release, when, and who recorded it |
| EP-13 Reproducibility | `EP-13-reproducibility.json` | Tool, catalogue, rule-set and analysis versions and hashes |
| EP-14 Annex | `EP-14-annex.<lang>.html` | Where each element can serve as evidence; verified quotes only |
| EP-15 Signatures and anchor | `EP-15-anchor.json`, `keys/*.pub.pem` | Audit-log entry of the release (server), public keys |
| EP-17 Logic archive | `EP-17-logic-archive.*`, `logic/*` | Human-readable programming logic of the final version, with hashes |
| — | `manifest.json`, `manifest.dsse.json` | Every file with SHA-256, and the signed statement |
| — | `VERIFY.md`, `SHA256SUMS` | How to check the pack |

Not in v1: EP-16 (field reconciliation) and EP-18 (manual text blocks).

**PDF is not available** in this version (ADR-0035, open question L-46). Every page is a
self-contained HTML file (no script, no external resources) that prints well to A4. Use your
browser's "Print to PDF" if you need a PDF.

## Before a pack can be made (FR-062)

LogicProof refuses to make a pack and lists **every** missing item if any of these fails:

- Every change has an **approved** change record that verifies with a trusted key. With the
  server, there is also a signed approval statement.
- The analysis result belongs to that record.
- **Test results are recorded** for every change:
  - the vendor's acceptance steps are confirmed;
  - no test failed;
  - every test the analysis suggests has an entry. A test you did not run is entered as
    "not run", with a note.
- The changes form **one chain**: from the final version of the previous release, through
  each change, to the final version.
- The final export files are unchanged since the analysis.
- At least one **vendor signature** (typed from the safety printout) and one
  **identification item** are entered. Each file named in the identification is part of the
  final version.

LogicProof does not run, observe or judge tests. It records where you documented each result
(for example "Test report TR-2026-118, page 4").

## On the server (web app)

Open a project and choose **Releases and serial numbers**.

| Who | Can |
|---|---|
| Any project member | See releases, download packs, see serial numbers and their timelines |
| Safety reviewer, Safety approver | Record test results for an approved change |
| Release manager | Create releases, assign serial numbers |
| Administrator | Move a release to the archive (API) |
| Nobody | Delete a release |

1. **Record test results.** In *Record test results*, choose the change. For each suggested
   test, enter where the result is documented, the result (passed, failed, not run) and a
   note if it was not run. Confirm the acceptance steps, then save. You can change the
   results until the change is part of a release.
2. **Create a release.** Enter:
   - the release label, manufacturer, machine type, the language of the pack pages and how
     the exports were made;
   - each vendor signature as the safety printout shows it. Creating the release records you
     as the person who confirmed it;
   - the identification items. A file path is the path of an export file as the change record
     names it, for example `safety/SafetyMain.s7dcl`. Its SHA-256 is taken from the signed
     record, never typed.

   Select the changes and the retention period (at least 5 years, default 10). If something
   is missing, the page lists every item and nothing is created.
3. **Download the pack.** The link in the Releases table gives a `.tar` file. The pack is
   built again from the stored data on every download. Two downloads with nothing changed in
   between are byte-identical. Serial numbers assigned later appear in EP-12, so the pack id
   of a later download differs; the table shows the pack id from release time.
4. **Assign serial numbers.** Enter a list (`P-0098, P-0101`) or a range (`P-0098..P-0102`)
   and the upload or commissioning date (`YYYY-MM-DD`). If a serial number already belongs to
   another release, the page lists it and asks for a reason; the move is logged.
5. **Serial timeline.** Click a serial number. The page shows every release that machine
   received, oldest first, with who recorded it, when, and the reason of each move (J6).

Every one of these actions writes an entry in the audit log (`test-record`, `release`,
`serial-assign`, `export`, `retention`).

### Retention and archive (FR-066)

Releases are never deleted through LogicProof. A delete request is refused and the attempt is
logged:

- **Within the retention period:** the answer names the date until which the release is kept.
- **After the retention period:** the answer points to the archive procedure.

The documented admin procedure is the **archive move**. An administrator calls
`POST /api/v1/projects/<project>/releases/<release>/archive` with `{"reason": "…"}` (at least
10 characters). It writes the release-time pack to `<data folder>/archive/<release>/<pack id>.tar`
and marks the release archived. The move, with its reason, is logged. Nothing is removed. To
dispose of archived packs after the retention period, follow your own records-management
procedure.

### API summary

| Method and path | Purpose |
|---|---|
| `GET /api/v1/projects/{pid}/releases` | Releases, candidates, what you may do |
| `POST /api/v1/projects/{pid}/releases` | Create a release (`409 release.preconditions` lists what is missing) |
| `GET /api/v1/projects/{pid}/releases/{rid}` | One release |
| `GET /api/v1/projects/{pid}/releases/{rid}/pack` | The pack (`.tar`) |
| `POST /api/v1/projects/{pid}/releases/{rid}/serials` | Assign serial numbers (`409 serial.reason-required`) |
| `POST /api/v1/projects/{pid}/releases/{rid}/archive` | Archive (administrators) |
| `DELETE /api/v1/projects/{pid}/releases/{rid}` | Always refused (`409 retention.active` / `retention.procedure`) |
| `GET /api/v1/projects/{pid}/serials` | Serial numbers in force |
| `GET /api/v1/projects/{pid}/serials/{serial}` | Timeline of one serial number |
| `PUT /api/v1/projects/{pid}/analyses/{aid}/tests` | Record test results |

Details: `services/api/DESIGN_NOTES.md` API-20.

Server packs contain the export files of the final version as they are and an SVG drawing of
every LAD/FBD network (ADR-0047). The server process itself reads no vendor files
(ADR-0029): the drawings are made by the separate, sandboxed analyzer process from exactly the
files that were checked against the signed change record, with the hints file of the last
analysis and in the pack language. They are the drawings `logicproof pack` makes from the same
folder. The server checks every drawing (SVG elements and attributes on an allow-list, no
scripts, links or external references) before it is put into the pack, and keeps the drawings
with the release, so a pack downloaded again later is the same bytes. If the drawings cannot
be made (for example the analyzer runs out of time or memory), the release is not created and
the server answers `500 release.drawings`; nothing is recorded. If the drawings are larger
than the analyzer's output limit (`analyzer.max_output_mib`, default 512 MiB), the message
says so (analyzer code `render.too-large`): your administrator raises the limit in the server
configuration and you create the release again. A pack never contains a cut-off set of
drawings.

The EP-17 page and `elements/EP-17-logic-archive.json` say how the archive was made (`source`):
`server-rendered` (server pack with drawings), `cli-rendered` (`logicproof pack`) or
`server-exports` (a release made by a server before ADR-0047: export files only; its pack is
rebuilt as it was).

## With the command line

```sh
logicproof pack --check --release release.json --key release.key
logicproof pack --release release.json --key release.key --program final/ --out pack.tar
logicproof verify-pack --pubkey release.pub pack.tar
```

`--check` only runs the preconditions. Exit codes:

| Code | Meaning |
|---|---|
| 0 | Every precondition is met (`--check`), or the pack was written |
| 1 | A precondition is not met: every missing item is listed and nothing is written |
| 2 | Usage or I/O error |

`--program` is the export folder of the final version. Its files must be exactly the new
version of the last change record. The logic archive gets:

- the SCL/ST text files;
- an SVG drawing of every LAD/FBD network;
- the other export files as they are.

`--out` ending in `.tar` writes a deterministic archive. Otherwise `--out` names a new folder.
The same inputs and key give byte-identical output.

### Release specification (`logicproof.release-spec/1`)

Paths are relative to the specification file.

```json
{
  "schema": "logicproof.release-spec/1",
  "release": {
    "release_id": "r-2026-12", "label": "Line 4 safety program 2.3",
    "project_id": "line4", "project_name": "Line 4",
    "manufacturer": "Example Maschinenbau GmbH", "machine_type": "Press P-400",
    "language": "en", "released_at": "2026-12-16T15:00:00Z",
    "released_by": {"id": "p-release-04", "role": "release-manager"},
    "export_method": "user-export", "engineering_tool": "TIA Portal V21",
    "signatures": [{"name": "collective F-signature", "value": "0x3C4F9A21",
      "source": "safety printout 2026-12-16, page 3",
      "confirmed_by": "p-release-04", "confirmed_at": "2026-12-16T14:30:00Z"}],
    "identification": [{"name": "Main", "kind": "program", "version": "2.3",
      "signature": "0x3C4F9A21", "file": "main.scl"}],
    "components": [], "retention_years": 10
  },
  "changes": [{"id": "1", "title": "Guard interlock: OR instead of AND",
    "record": "c1.record.dsse.json", "approval": null,
    "result": "c1.result.json", "tests": "c1.tests.json"}],
  "register": "register.json",
  "serials": [{"spec": "P400-0098..P400-0102", "date": "2026-12-17",
    "at": "2026-12-16T15:05:00Z", "by": {"id": "p-release-04", "role": "release-manager"}}],
  "record_keys": [],
  "previous_pack": null
}
```

Field notes:

- `changes`: oldest first. `record` is the signed change record (`logicproof record`).
  `result` is the analysis result (`logicproof impact --json --revalidation`).
- `approval` is a signed approval statement, or `null` when the record's own decision is
  `approved`.
- `record_keys`: public-key files of other keys that signed records (for example a server
  key). Records signed with `--key` need no entry.
- `serials`: `release_id` defaults to this release. Moving a serial number from another
  release needs a `reason`.
- `previous_pack`: the previous release's pack (folder or `.tar`). It must verify with
  `--key`'s public key, and EP-03 is filled from it.

The times in the specification are the recorded event times. The pack uses no other clock.

### Test record (`logicproof.test-record/1`)

```json
{"schema": "logicproof.test-record/1",
 "record_hash": "<record hash printed by logicproof record>",
 "recorded_at": "2026-12-16T14:00:00Z",
 "recorded_by": {"id": "p-tester-03", "role": "safety-reviewer"},
 "acceptance_confirmed": true,
 "tests": [{"test_id": "VT-01", "outcome": "passed",
            "reference": "Test report TR-2026-118, page 4", "note": ""}]}
```

`outcome` is `passed`, `failed` or `not-run`. A test that was not run needs a `note`.

## Checking a pack (FR-063)

Get the manufacturer's public key from a source other than the pack (the pack carries keys
under `keys/` so you can compare key ids, but a key inside the pack proves nothing about who
made it). Then:

```sh
logicproof verify-pack --pubkey release.pub pack.tar     # or the unpacked folder
```

The command needs no network. It checks:

- the signature over the manifest;
- the manifest itself;
- every file's size and SHA-256;
- that there are no files outside the manifest;
- that all elements are present;
- every signed change record and approval statement inside the pack.

Each check names the element and the file. Example after one byte of the impact summary was
changed:

```
FAILED   EP-06 elements/EP-06-impact.json   changed: recorded … , found …
Result: FAILED (1 of 51 checks): EP-06 elements/EP-06-impact.json.
The pack is not as generated.
```

Links inside a pack folder are refused. A `.tar` is read strictly: no links, devices,
absolute or `..` paths, or duplicate entries.

Without LogicProof, `sha256sum -c SHA256SUMS` in the pack folder checks the file contents.
It does not check the signature.

### Checking the signature by hand with OpenSSL

The pack's `VERIFY.md` (section "Check the signature by hand with OpenSSL") lists commands
that check the signature with standard tools: OpenSSL 3.0 or later, `jq` and the GNU
coreutils, in a POSIX shell, run in the unpacked pack folder. `manifest.dsse.json` is a DSSE
envelope. The Ed25519 signature covers the DSSE pre-authentication encoding
`PAE(type, body) = "DSSEv1" SP LEN(type) SP type SP LEN(body) SP body`, where LEN is the byte
length in ASCII decimal and SP is one space (DSSE protocol,
<https://github.com/secure-systems-lab/dsse/blob/master/protocol.md>, accessed 2026-12-16).
The commands:

1. decode the payload type, the payload and the signature;
2. build the PAE;
3. verify it with `openssl pkeyutl -verify -pubin -inkey <key> -rawin`, which prints
   `Signature Verified Successfully`;
4. check every subject of the signed in-toto Statement (`manifest.json` and every listed
   file) with `sha256sum -c`;
5. compare the subject list with the files present (`diff` prints nothing).

Get the pack public key from the manufacturer separately. The key files in `keys/` are
vouched for by the pack signature only.

The test `verify_md_openssl_commands_check_the_signature` in `crates/lp-pack` runs these
commands from the generated `VERIFY.md` on the golden pack. They must pass, and a wrong key,
a changed byte and an added file must each fail. The test is skipped, with the reason
printed, when a tool is missing. It was checked with OpenSSL 3.0.13, jq and GNU coreutils
on Linux. On macOS, the system `base64` and `sha256sum` differ (UNVERIFIED there). On
Windows, run the commands in WSL (a Linux shell): in Git Bash, `jq` for Windows ends its
lines with CR LF, so step 5 lists every file as different even for a correct pack (seen on
the GitHub Windows runner, 2026-12-17; the signature and checksum steps passed there). The
test is skipped on Windows for this reason.

A valid signature shows that the pack is unchanged since the holder of the key made it. It
does not show that the analysis, the dispositions or the tests are correct or complete.
