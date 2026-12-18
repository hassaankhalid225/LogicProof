# lp-evidence design notes (M6-lite: record + verify)

`lp-evidence` builds, signs and verifies **change records** (PRD F-050, F-056; M6-lite per
PRD §12.2 row 5: "M6-lite (record + verify) in v0.5; full pack in v1") and the **hash-chained
audit log** (ADR-0010). It is the single implementation of "what is hashed and signed" for the
CLI now and for `lp-server` and any verifier later (ARCHITECTURE §5, §12). LogicProof is
decision support: a record is evidence for review; a valid signature shows integrity and
origin of the record, not correctness of the analysis (EV-12). Decisions are EV-xx. All test
fixtures are SYNTHETIC; tests use throwaway keys (in memory, or in the cargo target temp
directory), never keys in the source tree.

## Public API

```rust
// Records (record.rs)
pub struct ChangeRecord { binding: Binding, decision: Decision }
impl ChangeRecord { subjects(), predicate(), statement(), sign(&dyn Signer) -> Result<Vec<u8>>,
                    from_statement(&Statement) -> Result<(ChangeRecord, Sha256Digest /*stated record hash*/)> }
pub struct Binding { tool_version, tool_versions: lp_ir::ToolVersions, catalogue_version, catalogue_hash,
                     mode, kills, old: InputVersion, new: InputVersion, register_sha256, register_hash,
                     hints_sha256: Option<_>, diff_hash, impact_schema, impact_sha256, impact_hash,
                     functions: Vec<FunctionVerdict>, unresolved_calls }
impl Binding { to_value(), record_hash(), check() }
pub struct InputVersion { files: Vec<(String, Sha256Digest)>, snapshot_id, project_sem, blocking }
pub struct Decision { reviewer, decision: DecisionKind /* approved | rejected | needs-analysis */, reason, at }
pub const NOTICE: &str;  pub fn snapshot_of(files) -> Result<Sha256Digest, String>;
// Formats
pub struct Envelope { payload_type, payload, signatures }   // DSSE (dsse.rs); pub fn pae(..)
pub struct Statement { subjects: Vec<Subject>, predicate_type, predicate } // in-toto v1
// Keys
pub trait Signer { fn public_key(&self) -> PublicKey; fn sign(&self, msg: &[u8]) -> Result<[u8; 64]>; }
pub struct FileSigner;  // from_pem, to_pem (Zeroizing), generate, from_seed
pub struct PublicKey;   // from_pem, to_pem, key_id, key_id_digest, verify (verify_strict)
// Verification
pub fn verify_record(bytes, &PublicKey) -> (Verification, Option<ChangeRecord>);
pub fn check_files(&mut Verification, side, &InputVersion, actual: &[(String, Sha256Digest)]);
pub struct Verification { checks: Vec<Check> }  // ok / failed / skipped / compare / passed / render_text
// Audit log (audit.rs)
pub struct AuditEntry; pub struct EntryInput; pub fn verify_chain(bytes) -> Result<Vec<AuditEntry>, ChainError>;
pub fn sign_checkpoint(log, time, &dyn Signer) -> Result<Vec<u8>>; pub fn verify_log(log, Option<(checkpoint, &PublicKey)>) -> Verification;
pub fn check_rfc3339(&str) -> Result<(), String>;
// Findings and dispositions (findings.rs, EV-23)
pub enum FindingSource { Reconciliation, Verdict, Rule }
pub struct Finding { id, source, kind, subject, text, candidates, blocking }
pub fn finding_id(FindingSource, &Value) -> String; pub fn finding_id_ok(&str) -> bool;
pub fn findings_of_result(&Value) -> Result<Vec<Finding>, String>;
pub struct DispositionEntry { finding_id, source, finding_kind, disposition, justification, by, role, at }
pub fn dispositions_value(&[DispositionEntry]) -> Value; pub fn dispositions_sha256(..) -> String;
pub fn check_dispositions(&mut Verification, Option<&[DispositionEntry]>, result: &Value);
```

The crate does no file, network or clock access; the only randomness is `FileSigner::generate`.
The CLI (`crates/lp-cli/src/evidence.rs`) does the file I/O and runs the analysis.

## Record format (summary)

A record file is the canonical JSON (RFC 8785, no trailing newline) of a **DSSE envelope**
`{"payload", "payloadType": "application/vnd.in-toto+json", "signatures": [{"keyid", "sig"}]}`
whose payload is the canonical JSON of an **in-toto Statement v1**:

- `subject[]` (plain SHA-256, recomputable with `sha256sum`): every file read from the old
  folder as `old/<path>`, every file of the new folder as `new/<path>` (sorted by path bytes),
  then `register`, `hints` (if used) and `impact-report` (the exact bytes written by
  `record --report-out`);
- `predicateType`: `https://logicproof.invalid/attestation/change-record/v1` (EV-03);
- `predicate`:
  - `schema`: `logicproof.change-record/1`;
  - `binding` (schema `logicproof.record-binding/1`): tool name and version,
    `analysis_version`, `tool_versions` (lpir schema, canon, catalogue, attr table, hash alg,
    analysis, components), `catalogue` {version, content_hash}, `options` {mode, kills},
    `inputs.old|new` {snapshot_id, project_sem, files (count), blocking}, `register` {sha256,
    sf_register_hash}, `hints` {given, sha256?}, `diff_hash`, `impact` {schema, sha256,
    analysis_hash, functions [{id, verdict}], unresolved_calls};
  - `record_hash` = `H(record, canonical binding)` (IR_SPEC §11, kind `record`);
  - `decision` {reviewer, reviewer_authenticated: false, decision, reason, at};
  - `notice`: the fixed [`NOTICE`] text.

Signature: Ed25519 over `PAE(payloadType, payload)` = `"DSSEv1" SP LEN(type) SP type SP
LEN(body) SP body`.

### Verifying without LogicProof (tested by hand, OpenSSL 3.0.13, 2026-12-16)

1. Base64-decode `payload` and `signatures[0].sig`; build the PAE bytes as above.
2. `openssl pkeyutl -verify -pubin -inkey k.pub -rawin -in pae.bin -sigfile sig.bin` →
   "Signature Verified Successfully".
3. Key id: `openssl pkey -pubin -in k.pub -outform DER | sha256sum` equals `keyid`.
4. `sha256sum` of each input file, the register, hints and the report equals its subject.

The `record`, `snapshot`, `sf.register` and `analysis` hashes need the domain-separated
hash of IR_SPEC IR-33 over canonical JSON; a third-party procedure for those belongs in
`VERIFY.md` of the v1 pack (ARCHITECTURE §12.5).

## Decisions

**EV-01 Format (ADR-0009 decision 1).** DSSE envelope + in-toto Statement v1, payload type
`application/vnd.in-toto+json` (in-toto attestation `spec/v1/envelope.md`, accessed
2026-12-16: "`payloadType` MUST be set to `application/vnd.in-toto.<predicate>+json` or to
`application/vnd.in-toto+json`"). PAE checked against the DSSE `protocol.md` test vector
(`DSSEv1 29 http://example.com/HelloWorld 11 hello world`, accessed 2026-12-16). **Deviation
to review:** ADR-0009 decision 2 lists `change-record/v1` as "record hash and status" and a
separate `approval/v1`. M6-lite has no server, no approvals and no record status, so one
`change-record/v1` statement carries the full binding *and* the reviewer's decision. In v1 the
server issues `approval/v1` statements that bind the record hash (FR-053); the change-record
predicate can then become a new schema version. Lead to confirm.

**EV-02 What the `record` hash covers (ADR-0011 composition).** Included now: input snapshot
ids (and `project.sem` of both versions), SF-mapping version (`sf.register` hash + register file
SHA-256), catalogue version and content hash (no rule sets exist yet), tool version and all
`ToolVersions`, analysis output hash (`analysis` hash of the impact report), plus options
(mode, kills), the change-set hash, the hints file, per-function verdicts and the count of
unresolved calls. **Not included because they do not exist in v0.5:** validation-plan version,
dispositions, final revalidation scope, change-classification answers, four-eyes policy id and
version. Adding them is a new binding schema (`logicproof.record-binding/2`). The decision is
outside the binding: an approval binds the record hash, so it cannot be part of it (ADR-0011).

**EV-03 Predicate type base.** ADR-0009 fixes the base "once the product domain is registered"
(ASSUMPTION there). Until then the base is `https://logicproof.invalid/attestation`, a reserved
`.invalid` name (RFC 6761), so no real domain is claimed. The verifier accepts exactly this
type. Changing the base later needs a decision on whether verifiers keep accepting this one
(open question Q-EV-1).

**EV-04 Decision section.** Fields: reviewer (as given, 1–200 chars, no control characters), a
fixed enum `approved | rejected | needs-analysis`, a non-empty reason (≤ 4,000 chars) and a
caller-supplied RFC 3339 time. `reviewer_authenticated` is always `false` and the verifier
refuses `true`: the CLI cannot authenticate anyone, and the record says so. This is **not** an
FR-053 approval (no role, no re-authentication, no four-eyes policy); that is v1 (ADR-0011,
ADR-0021 D-04). A pseudonymous person id is recommended over a name (ADR-0010,
PRIVACY_AND_DATA_FLOW PD-1; retention open as D-02 / L-31).

**EV-05 No clock, deterministic.** Neither the analysis nor `lp-evidence` reads the clock;
`--at` is supplied by the caller and checked as strict RFC 3339 (upper-case `T`/`Z`, valid
calendar date, fraction ≤ 9 digits, second 60 allowed). Ed25519 signatures are deterministic
(RFC 8032), so the same inputs, decision and key give a byte-identical record (tested in
`tests/tamper.rs` and `lp-cli/tests/evidence_cli.rs`).

**EV-06 One byte string per record (THREAT_MODEL SR-076, T-095).** Envelope files and payloads
must be exactly canonical JSON (no trailing newline), which also refuses duplicate keys,
whitespace and floats. After parsing, the verifier re-serialises the typed record and compares
bytes (`record.form`): unknown or missing members, reordered subjects and derived values that
disagree all fail. Exactly one signature per envelope; its `keyid` must be the trusted key's.

**EV-07 Base64.** A strict standard-alphabet codec (~80 lines, `src/base64.rs`) instead of a
dependency: padding required, unused bits must be zero, no whitespace or URL-safe symbols. Each
byte string has exactly one accepted encoding, so a changed character cannot decode to the
same bytes (property-tested). RFC 4648 §10 vectors pass.

**EV-08 `record` runs the analysis itself.** It does not accept an impact JSON: all bound
hashes then come from one run of this tool on the given files, and nothing in the record is
taken on trust from another file. The impact report is the canonical `logicproof.impact/1`
JSON; `--report-out` writes exactly the bytes whose SHA-256 is the `impact-report` subject
and whose `analysis` hash is the analysis output hash. The pipeline is the shared `lp-pipeline`
crate (M7), also used by `impact` and lp-server, so all three produce the same hashes. `record` exits 0 once the record is
written, whatever the verdicts: the verdicts are in the record and its output.

**EV-09 Subjects = the snapshot.** The input subjects are every file that intake read and
hashed (any status), i.e. the same set the `snapshot` id covers (lp-intake `walk`), so the
verifier recomputes both snapshot ids from the subject list (`inputs.*.snapshot`) and, given
the folders, from the files (`inputs.*.snapshot-recomputed`), naming every changed, missing
and extra file. Files must be sorted by path bytes without duplicates (`Binding::check`).

**EV-10 Ed25519 dependency.** `ed25519-dalek` 3.0.0, BSD-3-Clause (crates.io metadata and
ADR-0009), features `fast` + `zeroize` only (no `rand_core`, `pkcs8`, `serde`, `batch`);
verification uses `verify_strict` (ADR-0009 decision 3). New crates in `Cargo.lock`:
`curve25519-dalek` 5.1.0 (BSD-3-Clause), `ed25519` 3.0.0 and `signature` 3.0.0 (Apache-2.0
OR MIT), `subtle` 2.6.1 (BSD-3-Clause), `zeroize` 1.9.2 (Apache-2.0 OR MIT),
`curve25519-dalek-derive` 0.1.1 (MIT/Apache-2.0, proc macro), `fiat-crypto` 0.3.0 (MIT OR
Apache-2.0 OR BSD-1-Clause; only for the optional fiat backend), `rustc_version` 0.4.1 and
`semver` 1.0.28 (MIT OR Apache-2.0; build script) and `syn` 2 (proc macro). `sha2` 0.11 is shared with `lp-canon`. `cargo deny
check`: advisories, bans, licences, sources ok; one new duplicate-version warning (`syn` 2 and
3, build time only). All licences are on the POLICIES §2.1 allow-list, so D-03 / L-37..L-39 are
not touched. Note: `ed25519-dalek` forbids `unsafe` outside tests/batch; `curve25519-dalek`
uses `unsafe` in its SIMD (AVX2) backend. Our crates keep `#![forbid(unsafe_code)]`.

**EV-11 Randomness.** `getrandom` 0.4.4 (MIT OR Apache-2.0; already in the lock file through
`proptest`) is used once, in `FileSigner::generate`, to fill a 32-byte seed
(`getrandom::fill`); the seed buffer is wiped on drop. No other randomness.

**EV-12 Wording.** Every record carries [`NOTICE`]: a valid signature shows the record is
unchanged since signing and which key signed it; it does not show that the analysis is
correct or complete, and does not replace the vendor compare, the safety printout or the
functional tests. `verify` prints it after the result. The CLI wording test is word-based
(`certif*`, `guarant*`, `ensur*`, `prove/proves/proven`, `compliant`, `zertifiz*`, `garantier*`,
`konform`), because the decision value `approved` contains the substring "prove".

**EV-13 Key files.** RFC 8410 PEM, as `openssl genpkey -algorithm ed25519` writes them:
unencrypted PKCS#8 v1 private key and `SubjectPublicKeyInfo` public key. Key id = SHA-256 of
the DER `SubjectPublicKeyInfo` (ADR-0009 decision 4), checked equal to `openssl pkey -pubin
-outform DER | sha256sum`. `keygen` writes with "create new" (never overwrites), the private
key with mode 0600 on Unix; `record` and `audit checkpoint` refuse a private key file with any
group or other permission bit (as OpenSSH does). Key buffers are `Zeroizing`; `Debug` prints
only the key id; key material is never printed or logged. `*.key` and `*.pem` are already
git-ignored. **Deviation (deferred):** ADR-0009 decision 4 specifies an *encrypted* PKCS#8
instance key with a passphrase file readable only by `lp-server`; that is the v1 server key
(ADR-0021 D-04). The M6-lite CLI key relies on file permissions. On Windows no ACL check is
made (Q-EV-3).

**EV-14 `Signer` trait (ADR-0021 D-01).** `public_key()` and `sign(bytes) -> [u8; 64]`. Only
this crate builds what is signed (the PAE of a statement it built), so a PKCS#11 or `lp-server`
signer can be added without changing formats. The server's "no sign-arbitrary-bytes"
interface rule (SR-045) applies to the out-of-process signing service of v1, not to this
in-process trait.

**EV-15 Audit log file (ADR-0010).** ADR-0010 puts the server log in PostgreSQL; M6-lite uses
the same entry design in a file (also the natural export form): one canonical JSON entry per
line with `seq, ts, actor_id, action, object_type, object_id, object_hash, details, prev_hash,
entry_hash`; `entry_hash = H(audit.entry, canonical JSON of all other fields)`; genesis entry 0
names the key (`object_id` = key id) and the tool version, `prev_hash` = 64 zeros. Actions are
a fixed list of stable codes. `verify_chain` names the first broken entry (FR-065): wrong `seq`
(deleted, inserted, moved), wrong `prev_hash`, wrong `entry_hash` (changed), misplaced genesis,
non-canonical line, incomplete last line. `append` verifies the whole chain first and refuses
to extend a broken log. Signed checkpoints are `audit-checkpoint/v1` statements (ADR-0009
decision 2) with predicate `(seq, entry_hash, time)` and the SHA-256 of the log prefix as the
subject. **Residual (as in ADR-0010):** entries cut off the end are detected only against a
checkpoint or anchor that names a later entry; a full rewrite only against an anchor kept
outside the host. No file locking: one writer is assumed; interleaved concurrent appends are
detected as a broken chain at the next verify.

**EV-16 Verify output and exit codes.** Each check is `ok`, `FAILED` (with the reason) or
`skipped` (with why: file not given, different tool version). Exit 0 only if no check failed;
1 on any failure; 2 for usage errors. The re-run (`analysis.rerun`) runs only when the
recorded analysis version, canon version and catalogue content hash equal this tool's (IR-35:
hashes from different versions are never compared); otherwise it is skipped with the reason.

**EV-17 Record binding schema 2: the vendor-compare list (ADR-0026 condition 1).** When an
analysis used a typed `logicproof.vendor-compare/1` list, the binding is
`logicproof.record-binding/2` and carries `vendor_compare: {schema, sha256, content_hash,
typed_by}`: the plain SHA-256 of the list file, the `lp-canon` content hash of the parsed list
(`VendorCompareList::hash`, so a re-formatted file with the same content is recognisable) and
the person who typed it (free text, at most `MAX_TYPED_BY_CHARS` = 200, no control characters;
**stated, not authenticated** -- the verify check says so). The list is also a subject
(`vendor-compare`, between `hints` and `impact-report`). Without a list the binding stays
schema 1, byte for byte, so every existing record and pinned hash is unchanged. The parser
accepts both: schema 1 must not have the member, schema 2 must; the subject is cross-checked.
`logicproof verify --vendor-compare <file>` compares both hashes and re-runs the analysis with
the list; a schema-2 record without `--vendor-compare` skips those checks (and the re-run),
a schema-1 record given a list fails. `logicproof impact --vendor-compare` output is not
evidence-bound and says so.

**EV-18 `approval/v1` (ADR-0009 decision 2, EV-01).** A separate DSSE/in-toto statement,
predicate type `<base>/approval/v1`, schema `logicproof.approval/1`, signed by the server on
approval. Subject: `change-record` = SHA-256 of the signed record file. Predicate:
`decision: "approved"`, `record_hash`, `reviewer {id, display_name, role}`,
`reviewer_authenticated: true`, `reauthentication: "password"`, `policy {id, version}`,
`reason`, `at` and a notice (decision support; the approval states who approved, not that
the analysis is correct). The change record itself is unchanged (`reviewer_authenticated:
false` stays its meaning for CLI records): M6-lite CLI records stay valid and need no
approval. `verify_approval` checks envelope, payload type, signature, statement, form
(re-serialisation), reviewer fields, the record file digest, the record hash and that the
record's decision names the same reviewer, reason and time. CLI: `verify --approval <file>`
(checks named `approval.*`, appended to the record checks). The display name is personal
data inside a signed file that cannot be redacted later: see Q-EV-6.

**EV-19 Audit action codes.** `ACTIONS` gains `project-create` (server: project created,
details `{project}`) and `user-create` (server: account created through the API, details
`{person, admin}`; no name, no password). Member-role changes keep `role-change`, already
logged. Accounts added offline with `lp-server user-add` are logged too since M8 (Q-EV-7
resolved): `user-create` with details `{person, admin, channel: "offline"}` and the actor id
`lp-server.local-operator`; a broken chain refuses the account (services/api API-09).

**EV-20 `approval/v2` without a display name (ADR-0027 condition 3; resolves Q-EV-6).**
Predicate type `<base>/approval/v2`, schema `logicproof.approval/2`. Identical to v1 except
that `reviewer` is `{id, role}`: the pseudonymous actor id and the acting role, no display
name (personal data stays in the server's identity register, which can be redacted; the
signed file cannot). `lp-server` signs v2 only. `verify_approval` and `logicproof verify
--approval` accept both: a v1 statement must carry `display_name`, a v2 statement must not,
and the predicate type, schema and notice must belong to the same version (mixing is
refused). In Rust, `Reviewer::display_name: Option<String>` is `Some` for v1 and `None` for
v2; `Approval::version()` reports it. The `approval.reviewer` check line names the person
only for v1. v1 files made in M7 keep verifying unchanged. Tests: `tests/tamper.rs` runs the
approval binding and every-leaf tamper tests for both versions, checks that v2 carries no
name, and that the versions cannot be swapped under the signature.

**EV-21 Binding transfer document (`logicproof.binding-transfer/1`).** The `lp-analyzer`
process (services/api API-14) hands the record binding to `lp-server` as
`{schema, binding, subjects: [{name, sha256}]}` (`Binding::to_transfer_value`). The reader
(`Binding::from_transfer_value`) is strict: the binding is parsed with the record parser,
`check()`ed, re-serialised and compared, and the subject list must equal the one derived from
the binding (`binding_subjects`, shared with `ChangeRecord::subjects`). The server then
cross-checks file names and hashes against what it captured (lp-spool `read_output`). The
document is unsigned (the analyzer holds no key); the server signs only after approval, as
before.

**EV-22 Release-bundle manifest (`lp_evidence::bundle`, M8 part B; ADR-0012).** The offline
bundle carries `MANIFEST.dsse.json`: a DSSE envelope (same code as records) over an in-toto
Statement v1 whose subjects are every bundle file (relative `/` path, plain SHA-256, sorted;
`SHA256SUMS` included, the manifest itself excluded) and whose predicate
`<PREDICATE_BASE>/release-bundle/v1` is `{schema: "logicproof.release-bundle/1", product,
version, target, source_commit, source_date_epoch, files: [{path, size, executable}]}`.
`verify_bundle` checks envelope form, payload type, signature (exactly one, by the trusted
key), predicate, and then the folder: missing files, extra files, SHA-256 and size,
executable bit (skipped on Windows). Paths with `..`, `.`, empty components, backslashes,
colons or control characters are refused when signing and reading. No new dependency, no
new hash kind (plain SHA-256 subjects, as for records). The signing key is passed in at
build time (`logicproof sign-bundle --key`); the release root key and its custody stay a
founder decision (ADR-0021 D-09); CI and `just bundle` without a key use a throwaway key made
in a temporary folder and print that it is a test key. Not built: key rotation and expiry
(ARCHITECTURE Appendix B root → release key chain), minisign/cosign (ADR-0012: not in v1).
Tests: `bundle.rs` (deterministic signing, every single-byte manifest change, changed,
missing and extra files, executable bits, another key, bad paths) and `lp-cli` `bundle.rs`
(sign, verify, tamper, links refused).

**EV-23 Findings, dispositions and `approval/v3` (ADR-0034).** `findings.rs` derives the
findings that need a disposition from a result document (`logicproof impact --json`, as the
server stores it): every `vendor_compare.findings` entry (R1–R4, always blocking, RC-05) and
every `impact.functions` entry whose verdict is not exactly `not affected`. The id is `f-` +
SHA-256 hex of canonical `{"content", "domain": "logicproof.finding-id/1", "source"}` (pinned
by the test `pinned_id`). `approval/v3` (predicate type `<base>/approval/v3`, schema
`logicproof.approval/3`, its own notice) is v2 plus `dispositions`: entries `{finding_id,
source, finding_kind, disposition, justification, by, role, at}` strictly sorted by
`finding_id`, each checked (id form, known source and kind, R1 not `confirmed`, justification
rules as lp-workflow WF-04 except the policy-dependent sentence length, RFC 3339 time). A v3
statement must carry the array (possibly empty) and no display name; v1 and v2 must not carry
it; mixing versions under one signature is refused as before. `verify_approval` adds the line
`approval.dispositions` (count per kind and `dispositions_sha256`, the SHA-256 of canonical
`{"items": [...], "schema": "logicproof.dispositions/1"}`); it is skipped for v1 and v2.
`check_dispositions` cross-checks the entries against the findings of a re-run result
(`approval.dispositions-complete`: every blocking finding has exactly one entry, no entry
names an unknown finding, source and kind agree); `logicproof verify --approval` runs it when
`analysis.rerun` ran and matched the recorded impact hash, else reports it skipped. The change
record is unchanged. Audit `ACTIONS` gain `product-defect`, `comment`, `invalidation` (19
codes at that step; 22 since the release pack added `test-record`, `serial-assign` and
`retention`, 29 since single sign-on; see "Audit action count" below). Tests: `findings.rs` unit tests; `tests/tamper.rs` runs the binding, every-leaf
tamper and version-swap tests for v1, v2 and v3.

**EV-24 Binding schema 3: safety rule checks (ADR-0036).** When the analysis ran the safety
rule checks (`lp-rules`), the binding is `logicproof.record-binding/3`: schema 1 plus
`rules {set_id, set_version, content_hash, not_fully_checked, blocking, findings: [{id, rule,
blocking}]}`, and `vendor_compare` when a list was used (optional in schema 3). The full rule
report is inside the bound impact report (`impact.rules`, so `impact_sha256` and the
`analysis` hash cover it); the binding names the rule set and lists the finding ids so that
an approval visibly binds them and the review workflow can require a disposition per
blocking finding. `blocking` must equal the count of blocking findings; finding ids are
unique. Records without rule checks keep schema 1 or 2, byte for byte; verifiers accept 1,
2 and 3 and refuse a schema relabelled to another (`tamper.rs`
`schema_3_cannot_be_mixed_with_1_or_2_even_when_validly_signed`). `verify` prints a
`rules` line (set, version, hash, counts; "flags for review, never a verdict").

**EV-25 Rule findings are disposition findings (ADR-0038).** `findings_of_result` also
reads `impact.rules.findings` (after reconciliation and verdict findings, in report order).
For each one: source `rule`, kind = rule id, subject = location, text = the engine message, and
`blocking` = the finding's own flag. The id is `finding_id(Rule, finding)`, like the other
sources, and `rule_finding_id` = its `RF-` id, which record-binding/3 lists. A rule section
that cannot be read fails closed (wrong source, an id that is not `RF-` and 16 hex digits,
a `blocking` that is not a boolean). `check_dispositions` requires a justification on
every rule disposition. So `verify --approval` refuses an approval/3 that binds an
unexplained accepted deviation, and it checks rule dispositions against the re-run like every
other disposition (no change to approval/3). Tests in `src/findings.rs`:
`rule_findings_are_read_with_their_blocking_flag`, `unreadable_rule_sections_fail_closed`,
`every_rule_disposition_needs_a_justification`.

**EV-26 Release evidence pack: manifest, signed statement, offline verification (`pack.rs`;
ADR-0040; PRD FR-061, FR-063).** A pack is a set of files with `/`-separated relative paths
(ASCII letters, digits, `.`, `_`, `-`; no empty or dot-leading component). `manifest.json`
(`logicproof.pack-manifest/1`, canonical JSON) lists every other file with its element id
(`EP-01` … `EP-15`, `EP-17`, or `pack` for the reading aids), kind (one of 12), media type,
change id (records and approvals), size and plain SHA-256. `manifest.dsse.json` is a DSSE
envelope over an in-toto Statement v1 whose subjects are `manifest.json` and every listed
file, with predicate type `<base>/release-pack/v1` naming the pack, the release and the
manifest's SHA-256. `verify_pack(files, trusted)` reads no file itself and needs no network.
Checks, each named after what it covers: `pack.signature` (DSSE, Ed25519 `verify_strict`,
key id), `pack.statement` (type, predicate), `pack.manifest manifest.json` (SHA-256 against
the statement), `pack.manifest-form` (strict parse; re-serialisation equals the bytes),
`pack.subjects` (statement subjects equal manifest entries), one check `<element> <path>` per
listed file (present, size, SHA-256), `pack.extra` (no file outside the manifest),
`pack.elements` (all 16 elements present), and for each signed change record and approval
statement in the pack a check `<element> <path> (signed record|signed approval)` that runs
`verify_record` / `verify_approval` with the keys the pack carries under `keys/` (EP-15), so
the server key that signed a record is shown next to the pack key. A changed, missing,
renamed or added byte anywhere fails a check that names its element and path. Limits: 20 000
files, 64 MiB per file. Audit `ACTIONS` gain `test-record`, `serial-assign` and `retention`
(22 codes at that step, 29 since ADR-0041; ADR-0034's count of 19 was taken before them). Tests: `pack.rs` unit tests; the tamper and
golden tests live in `lp-pack` (PK-11, PK-12).

**EV-27 Single sign-on (ADR-0041).** `approval` accepts `reauthentication: "oidc"` next to
`"password"` in every version (v1–v3): a fresh sign-in at the site's OpenID Connect provider
(`prompt=login`, `auth_time` at most 5 minutes old, checked by lp-server). The field's shape
and meaning ("how the approver re-authenticated") are unchanged, so no new schema version; a
verifier built before this change refuses an `oidc` statement with
`reauthentication: "oidc", expected one of password` instead of misreading it (flagged in ADR-0041 for the
lead). Audit `ACTIONS` gain `sso.login`, `sso.link`, `sso.unlink`, `sso.reauth`,
`sso.refused`, `sso.request`, `sso.request-dismiss` (22 + 7 = 29 codes).

**EV-28 Graph size settings: binding schema 4 (2026-12-18; ADR-0060).** `AnalysisLimits`
(`max_counted_nodes`, `is_clone_budget`; defaults 5,000,000 each; allowed 1,000 to
100,000,000) is the analysis input that ADR-0060 made settable. `Binding::limits` is `None`
with the defaults and the binding keeps schema 1, 2 or 3 byte for byte. With other values the
binding is `logicproof.record-binding/4`: schema 3's members with `rules` optional, plus
`options.max_counted_nodes` and `options.is_clone_budget` (both required in 4, refused in 1–3).
`check()` refuses `Some(default)` (one value, one form) and out-of-range values; parsing does
not range-check, so a record signed by a later build with a wider range still verifies.
`verify_record` adds a `limits` check that names the values. Old verifiers refuse schema 4
with "unknown schema" rather than misreading it; old records (1–3) verify unchanged. Tests:
`tests/tamper.rs` (schema 4 round trip, every signed field tamper-evident, no mixing with 1–3,
one member alone refused).

**Audit action count.** `lp_evidence::audit::ACTIONS` currently has 31 codes: 19 after the
review workflow (ADR-0034, EV-23), 22 after the release pack (ADR-0040), 29 after single
sign-on (ADR-0041), 31 after `store-import` and `store-migration` (ADR-0047, ADR-0044 F-6). Counts stated elsewhere are as of their step; this sentence is checked
by `audit::tests::design_notes_state_the_action_count`.

## Verification checks

| Check | Recomputes | Needs |
|---|---|---|
| `envelope`, `envelope.payload-type` | canonical DSSE form, payload type | record |
| `signature` | Ed25519 `verify_strict` over PAE; keyid = trusted key id | record, `--pubkey` |
| `statement`, `record`, `record.form` | strict parse; typed re-serialisation equals payload | record |
| `record.hash` | `H(record, binding)` | record |
| `inputs.*.snapshot` | snapshot ids from the subject list | record |
| `record.binding`, `decision` | sorted files, ranges; decision fields | record |
| `vendor-compare`, `rules` | informational: the list and the rule checks the binding states | record |
| `inputs.*.files`, `inputs.*.snapshot-recomputed` | SHA-256 of every file; snapshot id | `--old`, `--new` |
| `register.file`, `register.content` | file SHA-256; `sf.register` hash | `--register` |
| `hints` | file SHA-256 | `--hints` |
| `report.file`, `report.analysis-hash` | file SHA-256; `analysis` hash | `--report` |
| `analysis.rerun`, `analysis.*.project-sem`, `analysis.catalogue`, `analysis.diff-hash`, `analysis.impact-hash` | the whole analysis with the recorded options | `--old --new --register` (+ `--hints`) |
| `approval.*` (`signature`, `record-file`, `record-hash`, `reviewer`, `decision`, `dispositions`) | approval statement against the record (EV-18, EV-20, EV-23) | `--approval` |
| `approval.dispositions-complete` | approval/3 dispositions against the re-run's findings (EV-23) | `--approval` + re-run inputs |
| `audit.chain`, `audit.checkpoint*` | chain; checkpoint signature, entry hash, prefix SHA-256 | `audit verify` |

## Tamper-test coverage (M6 gate "tamper test detects any modification")

`crates/lp-evidence/tests/tamper.rs`:
- every byte of a signed record XOR 0x01, 0x20 and 0x80, one at a time (exhaustive), plus
  truncation, appended newline/space, duplicated record, empty file;
- every leaf (string, number, boolean) of the signed statement changed, envelope re-encoded with
  the old signature → `signature` FAILED (> 40 fields, exhaustive);
- validly re-signed but inconsistent statements (wrong stated record hash, subject removed,
  subject hash changed, subjects reordered, extra predicate member) → consistency checks fail;
- wrong key; invalid records refused before signing; determinism;
- property tests: random decision content × random byte × random mask; any input-file change
  (content, deletion, addition, rename) named by `check_files`;
- audit: property test over random logs (2–12 entries) × deletion, duplication, reordering,
  any byte flip of any line, cut inside the last line, inserted well-formed entry; tail
  truncation and full rewrite detected with a checkpoint; every byte of a checkpoint flipped;
  first broken entry named.

`crates/lp-cli/tests/evidence_cli.rs` (end to end through the binary): keygen mode 0600 and
no key on stdout/stderr, never overwritten; key readable by others refused; record → verify
passes all 26 checks; byte-identical second record; record never overwritten; one byte flipped
in each input file (old and new), register, hints and report at three positions → exit 1;
every 7th byte of the record → exit 1; wrong key → `signature` FAILED; extra and missing files
named; audit init/append/checkpoint/verify, and deletion, duplication, reordering,
modification, tail truncation and partial line all exit 1, with `append` refusing to extend a
broken log.

## Regulation mapping

Only clauses already cited in `docs/research/01-regulation.md` (verbatim MR text in §B1, guide
statements in §B4) are used. The duties in MR Annex III 1.1.9 ¶4–5 and 1.2.1(f) are on the
**machine**; LogicProof is engineering-side and only *supports* them (research/01
"Implications" 1; PRD §8.1 principle 1). The record does not meet any requirement by itself.

| Record field | Supports | Anchor (as cited in research/01) | Still required |
|---|---|---|---|
| `subject[]` per-file SHA-256, `inputs.*.snapshot_id`, `project_sem` | Identification of the safety software versions before and after a change, by hash | MR Annex III 1.1.9 ¶3 ("identified as such"); guide on ¶3 countermeasures: "hashes, checksums", "signature verification" | Identification on the machine (1.1.9 ¶4: "identify the software installed on it") |
| DSSE signature, `keyid`, canonical form, `record.form` | Tamper evidence of the engineering-side record | MR Annex III 1.1.9 ¶3 ("adequately protected against accidental or intentional corruption"); guide: "signature verification", "cryptographic message authentication code" | Protection of the software and data on the machine |
| `binding.impact` (verdicts, analysis hash), `diff_hash`, report subject | Engineering-side evidence of what changed and which safety functions the analysis flags | MR Annex III 1.1.9 ¶5 ("evidence of … a modification of the software … or its configuration"; guide: "changes to safety program sequences or algorithms"); Recital (26) (no re-testing of parts "not affected by the modification"); Annex IV Part A (g) ("reports and/or results of the design calculations, tests, inspections and examinations") | The machine collects intervention evidence itself; the engineer decides scope and runs the tests |
| `decision` {reviewer, decision, reason, at} | Who reviewed the change and when, as stated | Guide on ¶5: "all changes and safety-related interventions (authorised or unauthorised) can be traced and recorded" | Authenticated approvals and role policy (v1, FR-053); roles stated in the manual (GS-IFA-M25 T20, PRD §8.4) |
| `tool_versions`, `analysis_version`, `catalogue`, `options` | Reproducibility of the analysis (EP-13) | — (master prompt §9 determinism) | — |
| Audit log chain + checkpoints | Engineering-side ledger with tamper evidence; ≥ 5/10-year retention is a v1 product function | MR Annex III 1.2.1(f) tracing log "enabled for five years after such upload" (DE: "bis zu fünf Jahre"; guide: "at least five years", "reliable storage location"); Art. 10(3) technical documentation ≥ 10 years | The machine's own tracing log (1.2.1(f)); retention enforcement and WORM storage (v1, ADR-0010 decision 7) |
| — | CRA | research/01 cites CRA Art. 71(2), Art. 14, Annex I Part II(1) (SBOM), Annex VII 2(b), Art. 13(24), Recital 53. None maps to a record field; Recital 53 (one evidence tool serving MR and CRA is coherent) is context only. CRA Annex I Part I security properties (e.g. integrity) are **not** quoted in research/01: `UNVERIFIED`, not mapped | SBOM and CRA duties of the machine and of LogicProof itself (EP-11, A-5) |

## Deferred to v1 (M7 and later)

- Release evidence pack (EP-01..EP-18), manifest, `VERIFY.md`, HTML/PDF renderings (F-051,
  ADR-0020); per-element "names the failing element" across a whole pack (FR-063).
- Server signing module and instance key (encrypted PKCS#8, passphrase file; ADR-0009 d4,
  ADR-0021 D-01/D-04), PKCS#11/HSM, customer PKI certificates (X.509 chain in packs), ECDSA
  P-256 alternative, key registry and rotation/revocation statements (NFR-025).
- Dispositions, validation plan, final scope, classification answers in the binding (EV-02).
  (Authenticated approvals, four-eyes policy, re-authentication and the stale-approval check
  are in lp-server since M7: EV-18, services/api API-07/08.)
- PostgreSQL audit log with INSERT-only role, transactional appends, scheduled checkpoints,
  retention enforcement, identity register (ADR-0010 decisions 2–9); RFC 3161 time stamps.
- Pack encryption (not by default, ADR-0021 D-05); fuzz target for the verifier (T-095).

## Open questions

- **Q-EV-1** Predicate type base URI (EV-03): which domain, and do verifiers keep accepting the
  `.invalid` base for records made before?
- **Q-EV-2** Should `change-record/v1` carry the full binding (as now) or only the record hash
  and status with a separate `approval/v1` (ADR-0009 decision 2 as written; EV-01)?
- **Q-EV-3** Windows: how to check that a private key file is readable only by its owner (ACLs);
  today no check is made there.
- **Q-EV-4** Should `record` also append an audit entry automatically (needs an actor id and a
  log path)? Today the user runs `audit append --action record --object-hash <record hash>`.
- **Q-EV-6** Resolved by EV-20 (`approval/v2`: id and role only). Open remainder: how long
  the identity register keeps the mapping from id to name (D-02 / L-31, counsel).
- **Q-EV-7** Resolved: offline `user-add` writes `user-create` (EV-19).
- **Q-EV-5** Reviewer identity in a CLI record: free text today; v1 uses pseudonymous person
  ids from the identity register (PD-1). Retention of names: D-02 / L-31 (counsel).
