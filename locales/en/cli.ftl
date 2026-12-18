# LogicProof command line — messages, English (lp-cli, ADR-0048). The help texts are in
# cli-help.ftl. Every key exists in every language (NFR-070; lp-i18n test). Wording follows
# POLICIES_DRAFT §6: LogicProof flags and suggests and produces evidence; people decide.
# Machine-readable output (--json, hashes, records, SARIF, exit codes) never comes from here.

## Shared

cli-see-help = Run `{ $command } --help` for the usage.
cli-unknown-command = unknown command: { $command }
cli-lang-needs-value = --lang needs a value: en or de
cli-lang-invalid = --lang "{ $value }": expected en or de
cli-lang-env-invalid = { $variable }="{ $value }": expected en or de; set it to en or de, or unset it
cli-given-twice = { $option } given twice
cli-needs-value = { $option } needs a value
cli-needs-file = { $option } needs a file
cli-unknown-option = unknown option: { $option }
cli-unknown-argument = unknown argument: { $argument }
cli-unexpected-argument = unexpected argument: { $argument }
cli-unknown-subcommand = unknown subcommand: { $name } (expected { $expected })
cli-no-subcommand = no subcommand given (expected { $expected })
cli-unknown-mode = unknown mode: { $mode }
cli-required = { $option } is required
cli-needs-option = { $option } needs { $needed }
cli-go-together = { $first } and { $second } go together
cli-exclusive = { $first } and { $second } exclude each other
cli-option-not-for = { $option } is not an option of { $command }
cli-one-folder = only one folder can be given
cli-one-or-two-folders = expected one folder, or an old and a new folder
cli-no-folder = no folder given
cli-expected-old-new = expected an old and a new folder
cli-not-folder = { $path }: not a folder
cli-folder-error = { $path }: { $error }
cli-not-utf8 = { $path }: not UTF-8 text; save the file as UTF-8
cli-not-json = { $path }: not JSON: { $error }
cli-not-sha256 = not a SHA-256 hex digest: "{ $value }" (expected 64 hex digits)
cli-invalid-file = { $path } is not valid: { $errors }
cli-invalid-nothing-loaded = { $path } is not valid; nothing was loaded:
cli-cannot-read = cannot read { $path }: { $reason }
cli-cannot-write-output = cannot write the output: { $reason }
cli-exists-already = { $path }: already exists; give a new path (existing files are never overwritten)
cli-internal-error = internal error: { $error }
cli-graph-too-large = the { $mode } graph of this project would have more than { $limit } op and call-linkage nodes (at least { $counted }; { $frames } analysed copies of blocks; analysis.max_counted_nodes); nothing was analysed. Use the default mode ci+refine, which keeps the ci results when the is graph is too large, or analyse a smaller folder. If this computer has the memory for a larger graph, the limit can be raised with --max-graph-nodes
cli-graph-too-large-ci = the ci graph of this project would have more than { $limit } op and call-linkage nodes (at least { $counted }; { $frames } analysed blocks; analysis.max_counted_nodes); nothing was analysed. Analyse a smaller folder, for example only the PLC programs that belong together. If this computer has the memory for a larger graph, the limit can be raised with --max-graph-nodes
cli-limit-invalid = { $option } needs a whole number from { $min } to { $max } (digits only), not "{ $value }"

## Input and output errors (the reason after "<path>: ")

cli-io-error = { $path }: { $reason }
cli-io-not-found = no such file or folder
cli-io-permission-denied = permission denied; check the access rights
cli-io-already-exists = already exists
cli-io-is-a-folder = is a folder, expected a file
cli-io-not-a-folder = a part of the path is not a folder

## Keys

cli-key-permissions = { $path }: private key file is accessible by other users (mode { $mode }); run `chmod 600 { $path }`
cli-key-invalid = { $path }: not a usable private key: { $error }
cli-pubkey-invalid = { $path }: not a usable public key: { $error }

## ir

cli-ir-dialect-invalid = --dialect needs scl or st, got "{ $value }"
cli-ir-dialect-needs-value = --dialect needs a value: scl or st
cli-ir-modes-exclusive = --dump, --hashes and --pres cannot be combined
cli-ir-one-file = only one file can be given
cli-ir-file-options = --dialect, --body and --res apply to single files only
cli-ir-no-file = no file given
cli-ir-nearest-only = --nearest applies to SimaticML files only
cli-ir-dialect-only = --dialect and --body apply to ST/SCL files only
cli-ir-res-only = --res applies to .s7dcl files only

## slice and rules

cli-slice-unknown-kind = unknown kind: { $kind }
cli-slice-no-criterion = no criterion given (--criterion, --register, --boundary or --feeders)
cli-slice-criterion-invalid = criterion { $criterion }: { $error }
cli-rules-did-not-run = the rule checks did not run

## cache

cli-cache-max-mib-invalid = --cache-max-mib: not a size in MiB: { $value }
cli-cache-mib = { $whole }.{ $tenth } MiB
cli-cache-no-folder = no cache folder (give --cache <dir>)
cli-cache-folder = cache folder { $folder }
cli-cache-empty =
    cache folder { $folder }
    no cache here yet (nothing stored)
cli-cache-stats =
    cache folder { $folder }
    entries { $entries } ({ $entries_size })
    temporary files { $tmp_files } ({ $tmp_size })
cli-cache-cleared =
    cache folder { $folder }
    { $files ->
        [one] removed 1 file
       *[other] removed { $files } files
    }
cli-cache-verify-intact = entries checked and intact { $entries }
cli-cache-verify-damaged = damaged entries { $entries }
cli-cache-verify-removed =
    { $entries ->
        [one] removed 1 damaged entry; it is computed again when needed
       *[other] removed { $entries } damaged entries; they are computed again when needed
    }
cli-cache-verify-hint = Damaged entries are never used (each read is checked). Run `logicproof cache verify --fix` to remove them.

## keygen, record, audit

cli-keygen-failed = cannot generate a key: { $error }
cli-keygen-done =
    key id       { $key_id }
    private key  { $private } (keep secret; never commit or send it)
    public key   { $public } (give this to whoever verifies records)
cli-register-invalid = register is not valid: { $errors }
cli-hints-invalid = hints are not valid: { $errors }
cli-vendor-compare-invalid = vendor-compare list is not valid: { $errors }
cli-record-decision-invalid = --decision "{ $value }": expected approved, rejected or needs-analysis
cli-record-decision-fields = the decision is not complete: { $errors }
cli-record-exists = { $path }: already exists (records are never overwritten)
cli-sign-failed = cannot sign the record: { $error }
cli-record-done =
    record      { $out }
    record hash { $record_hash }
    key id      { $key_id }
    analysis    { $analysis } (impact hash { $impact_hash })
    decision    { $decision } by { $reviewer } at { $at }
cli-record-vendor-compare = vendor list { $sha256 } (typed by { $typed_by }; bound into the record, schema { $schema })
cli-record-limits = graph limits analysis.max_counted_nodes { $max_counted_nodes }, analysis.is_clone_budget { $is_clone_budget } (not the defaults; bound into the record, schema { $schema })
cli-record-rules =
    rules       { $set } { $version }: { $findings ->
        [one] 1 finding
       *[other] { $findings } findings
    }, { $blocking } blocking, { $not_checked ->
        [one] 1 rule
       *[other] { $not_checked } rules
    } not fully checked (bound into the record, schema { $schema }; see `logicproof impact --rules`)
cli-record-note-incomplete = note: the analysis reported blocking diagnostics or calls of unknown code; see `logicproof impact`
cli-record-notice = This record is evidence for a review by a qualified person. A valid signature shows that the record has not changed since it was signed and that it was signed with the named key. It does not show that the analysis is correct or complete, and it does not replace the vendor compare, the safety printout or the functional tests. LogicProof flags and suggests; people decide.
cli-verify-one-record = expected one record file
cli-audit-one-log = expected one log file
cli-audit-init-done = audit log { $log } created; genesis entry { $entry_hash } names key { $key_id }
cli-audit-details-object = { $path }: expected a JSON object
cli-audit-broken-nothing-appended = audit log { $log } is broken; nothing appended.
cli-audit-append-done = appended seq { $seq } ({ $action }) entry_hash { $entry_hash }
cli-audit-expect-head-invalid = --expect-head: expected <seq>:<entry_hash> (decimal, 64 hex digits)
cli-audit-pubkey-pairing = --checkpoint and --anchor-from need --pubkey (and --pubkey needs one of them)
cli-audit-broken-no-checkpoint = audit log { $log } is broken; no checkpoint written.
cli-audit-checkpoint-done = checkpoint { $out } signed by key { $key_id }; keep a copy outside this machine (anchor)

## report and render

cli-report-one-input = expected one result or impact-report file
cli-report-project-mismatch = { $option }: this folder has project hash { $sem }, the result was made from { $stated }; give the folders the analysis was run on
cli-report-no-project-hash = { $option }: the input has no { $key }; diagrams need the result document of `impact --json`
cli-report-format-invalid = --format "{ $value }": expected html, json, sarif or pdf
cli-report-pdf-unavailable = PDF output is not available in this version: the PDF libraries evaluated (Typst) do not pass the dependency licence and advisory gates (ADR-0035, docs/legal/OPEN_QUESTIONS.md L-46). Use --format html and print it to PDF, or use json or sarif.
cli-report-done = wrote { $out } ({ $format }, { $lang }): report JSON SHA-256 { $report_sha256 }, impact hash { $impact_hash }
cli-report-record-verified = , record { $record_hash } (signature verified)
cli-report-record-not-checked = , record { $record_hash } (signature not checked)
cli-report-not-drawn =
    { $networks ->
        [one] 1 more changed network is not drawn
       *[other] { $networks } more changed networks are not drawn
    } (limit { $limit }); use `logicproof render`
cli-render-folders = expected one folder, or an old and a new folder
cli-render-unit-ambiguous = --unit "{ $unit }" names { $count } blocks; give the identity key: { $keys }
cli-render-network-invalid = --network "{ $value }": expected a number from 1
cli-render-one-folder = one folder needs --unit and --network
cli-render-no-block = { $folder }: no block "{ $unit }"
cli-render-no-network = { $folder }: "{ $unit }" has no network { $network }
cli-render-no-network-either = no network { $network } of "{ $unit }" in either version
cli-render-list-heading = Networks named by the change set (unit, network):
cli-render-list-none = none
cli-render-done = wrote { $out }: { $title }

## pack and bundles

cli-pack-required = the pack folder or archive is required
cli-pack-one = exactly one pack folder or archive
cli-pack-spec-string = { $context }: { $field } must be a string
cli-pack-spec-string-or-null = { $context }: { $field } must be a string or null
cli-pack-spec-object = { $context }: must be an object
cli-pack-spec-unknown-field = { $context }: unknown field "{ $field }"
cli-pack-spec-schema = { $path }: schema must be "{ $schema }"
cli-pack-spec-invalid = { $context }: { $field }: { $error }
cli-pack-spec-list = { $context }: { $field } must be a list
cli-pack-spec-record-keys = { $context }: record_keys must list file names
cli-pack-not-final = { $folder }: this folder is not the final version of the release (its files differ from the new version of change { $change })
cli-pack-changed-while-building = { $path }: changed while the pack was being built; run the command again
cli-pack-render-failed = { $unit }: network { $network }: { $error }
cli-pack-release-key-required = --release and --key are required
cli-pack-previous-invalid = previous_pack { $path }: { $error }
cli-pack-check-ok = release { $release }: every release precondition is met.
cli-pack-program-out-required = --program and --out are required (or use --check)
cli-pack-refused = release { $release }: the release pack was NOT generated. Missing ({ $count }):
cli-pack-done =
    pack     { $pack }
    release  { $release }
    files    { $files } (+ { $manifest }, { $statement })
    manifest SHA-256 { $manifest_sha256 }
    key id   { $key_id }
    written  { $out }

    Check it with: logicproof verify-pack --pubkey <public key> { $out }
cli-bundle-required = the bundle folder is required
cli-bundle-one = exactly one bundle folder
cli-bundle-sign-required = --key, --target and --source-date-epoch are required
cli-bundle-epoch-invalid = --source-date-epoch: seconds since 1970
cli-bundle-exists = { $file } exists already in the bundle folder; start from a fresh bundle folder
cli-bundle-signed =
    { $files ->
        [one] signed 1 file
       *[other] signed { $files } files
    } ({ $manifest }, { $sums })
    key id  { $key_id }
