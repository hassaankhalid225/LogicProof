# LogicProof command line (`logicproof`): help and usage texts — English (ADR-0048).
# One message per command, shown by `logicproof <command> --help`. Keys must exist in every
# locale with the same order (NFR-070; lp-i18n tests). Golden files of the rendered text:
# crates/lp-cli/tests/golden/help/. Command names, options, file formats, schema ids and
# rule ids are not translated. Wording rules: flags, suggests, evidence; never certifies,
# guarantees, safe or compliant (wording tests in lp-i18n).
# Fluent syntax: the common indentation of a message is removed; a line that starts with
# [ * or . and every brace is written as a placeable ({"["}, {"{"}). A placeable at the start
# of a line carries that line's own indentation, which Fluent would otherwise drop.

cli-help =
    logicproof: flags which safety functions a PLC code change may affect and produces
    evidence for review by a qualified person.

    USAGE:
        logicproof [--lang en|de] [--version | --help]
        logicproof [--lang en|de] <command> [OPTIONS] ...
        logicproof ir [OPTIONS] <file>     lower an ST/SCL, SimaticML, SIMATIC SD or L5X file to IR
                                           (see `logicproof ir --help`)
        logicproof ir [OPTIONS] <folder>   link a folder of exports into one project
        logicproof inventory [--json] <folder>
                                           list, hash and classify every file of a folder
        logicproof safety boundary|suggest|check [OPTIONS] <folder>
                                           safety boundary, draft safety-function suggestions,
                                           register check (see `logicproof safety --help`)
        logicproof slice [OPTIONS] <folder>
                                           slices of criteria, witness paths and the
                                           standard-to-safety feeder trace (see
                                           `logicproof slice --help`)
        logicproof diff [OPTIONS] <old-folder> <new-folder>
                                           semantic changes between two versions (see
                                           `logicproof diff --help`)
        logicproof impact [OPTIONS] --register <file> <old-folder> <new-folder>
                                           flags which confirmed safety functions the changes
                                           may affect, with evidence (see
                                           `logicproof impact --help`)
        logicproof cache stats|verify|clear [--cache <dir>]
                                           the local result cache of `diff` and `impact` (see
                                           `logicproof cache --help`)
        logicproof rules list|check [OPTIONS] ...
                                           safety rule checks that flag patterns for review (see
                                           `logicproof rules --help`)
        logicproof keygen --out <prefix>   Ed25519 key pair for signing evidence
        logicproof record [OPTIONS] <old-folder> <new-folder>
                                           runs the impact analysis and writes a signed change
                                           record with the reviewer's decision (see
                                           `logicproof record --help`)
        logicproof verify [OPTIONS] --pubkey <file> <record>
                                           checks a change record offline (see
                                           `logicproof verify --help`)
        logicproof report [OPTIONS] --out <file> <result>
                                           change impact record as HTML, JSON or SARIF, EN or DE
                                           (see `logicproof report --help`)
        logicproof render [OPTIONS] <folder> | <old-folder> <new-folder>
                                           SVG of a LAD/FBD network or of its old and new version
                                           side by side (see `logicproof render --help`)
        logicproof audit init|append|verify|checkpoint ...
                                           hash-chained audit log (see `logicproof audit --help`)
        logicproof pack --release <spec> --key <file> --program <folder> --out <path>
                                           release evidence pack with signed manifest (see
                                           `logicproof pack --help`)
        logicproof verify-pack --pubkey <file> <pack-folder | pack.tar>
                                           checks a release evidence pack offline (see
                                           `logicproof verify-pack --help`)
        logicproof verify-bundle --pubkey <file> <bundle-folder>
                                           checks an offline release bundle before installation
                                           (see `logicproof verify-bundle --help`)
        logicproof sign-bundle [OPTIONS] <bundle-folder>
                                           release step: signs a bundle manifest (see
                                           `logicproof sign-bundle --help`)

    LANGUAGE:
        --lang en|de    Language of the help and of the messages; may come before or after
                        the command. Without it: LOGICPROOF_LANG (en or de), else the locale
                        (LC_ALL, then LC_MESSAGES, then LANG: de_* is German), else English.
                        The analysis text output and the check lists of verify, verify-pack,
                        verify-bundle and audit verify stay English. JSON, SARIF, records,
                        packs, hashes and exit codes are the same in every language. Report
                        and drawing files follow --lang only (see `logicproof report --help`).

cli-help-ir =
    USAGE:
        logicproof ir [--dialect scl|st] [--body] [--dump | --hashes] [--pres] <file>
        logicproof ir [--res <file.s7res>] [--dump | --hashes] [--pres] <file.s7dcl>
        logicproof ir [--dump | --hashes] <file.s7res>
        logicproof ir [--nearest] [--dump | --hashes] [--pres] <file.xml>
        logicproof ir [--nearest] [--dump | --hashes] [--pres] <folder>

    Lowers an ST/SCL source file, a SimaticML (TIA Portal Openness XML) export or a SIMATIC SD
    file (.s7dcl) into LogicProof IR and prints canonical JSON with the semantic hash (unit.sem)
    of every unit. SimaticML is detected by the .xml extension or by its root element (Document
    or SW.*). SD LAD/FBD networks in the documented subset (contacts, coils, A/O/NOT, branches,
    TON) are folded like SimaticML; any other SD LAD/FBD network is provisional: its graph is
    recorded, its effects are flagged as one opaque op. For an .s7res file, prints its texts.

    For a folder, every file is listed (symbolic links are never followed), hashed and detected
    by content; all SimaticML, SD, SCL and ST files are linked into one project (merged global
    symbols, call graph, instance tree, tasks, F-runtime groups) and the JSON carries the snapshot
    id over all files read, `project.sem` and every `unit.sem`. Each .s7res file supplies the
    texts of the .s7dcl file with the same name. ZIP archives and L5X files are listed, not read.

    OPTIONS:
        --dialect scl|st   Source dialect (default: from the extension; .st = IEC ST, else SCL)
        --body             The file is a bare statement list (lowered as the body of unit BODY)
        --res <file>       SD only: take titles and comments from this .s7res file (never read
                           implicitly)
        --nearest          SimaticML only: read an unsupported namespace version with the nearest
                           supported one (provisional, widened) instead of making units opaque
        --dump             Human-readable listing instead of JSON
        --hashes           Only `<unit.sem>  <unit SIK>` lines (folders: snapshot and
                           project.sem first)
        --pres             Include the presentation form of every unit in the JSON

    EXIT CODES:
        0  lowered without blocking diagnostics
        1  lowered, but some text was made opaque or left unparsed, or (folders) a file was
           skipped or a symbol is defined twice (blocking diagnostics)
        2  usage or I/O error

cli-help-inventory =
    USAGE:
        logicproof inventory [--json] <folder>

    Lists every entry of a folder without following symbolic links: each file with its status
    (read, not-supported, unrecognised, skipped), detected format and SHA-256, and a reason for
    every file that is not read. Ends with the counts and the snapshot id over all files read.

    OPTIONS:
        --json   Canonical JSON instead of text

    EXIT CODES:
        0  every entry was listed and no file was skipped for a blocking reason
        1  some entry is blocking (symbolic link, unsafe or colliding name, limit, read error)
        2  usage or I/O error

cli-help-safety =
    USAGE:
        logicproof safety boundary [--hints <file>] [--json] <folder>
        logicproof safety suggest [--hints <file>] [--register <file>] <folder>
        logicproof safety check [--hints <file>] [--json] --register <file> <folder>

    boundary  Lists the safety boundary of a folder of exports linked into one project: F-blocks,
              F-DBs, F-I/O (confirmed or candidate), F-runtime groups (confirmed or inferred), the
              standard data read by the safety program (compare with the safety summary list of
              standard tags) and standard data written by safety code, each with the ops that
              give the evidence. With safety/standard tag classes (Rockwell GuardLogix-style
              `Class`), it also lists alias tags resolved to their base and flags accesses across
              the class boundary (rules CL-01..CL-09: e.g. standard code writing a safety tag or a
              safety module's :SI/:SO tag; CL-03 is one summary per project naming the units that
              may write any location, all of them in --json). These are flags for review; the
              vendor behaviour they refer to is UNVERIFIED, and they never change slices or
              verdicts.
    suggest   Prints a register (JSON) with draft safety functions suggested by fixed rules, each
              with rule id, confidence and rationale. Drafts are never used for analysis until a
              person sets status to confirmed. With --register, the existing functions are kept
              and only safety outputs that no function lists get suggestions.
    check     Checks a register against the project: unknown references, references naming an
              alias tag (CL-10: analysed as the alias's base; blocking if the alias does not
              resolve), safety outputs in no confirmed function, functions without
              outputs or tests, unconfirmed F-runtime groups, and the class-isolation flags of
              boundary (CL-01..CL-09, with unit, rung or line, classes and alias chain). Prints
              the register hash and the slicing criteria of confirmed functions.

    OPTIONS:
        --hints <file>      Model hints (OB kinds, F-runtime groups, F-I/O channels); see
                            crates/lp-safety/REGISTER_FORMAT.md
        --register <file>   Safety-function register (JSON)
        --json              Canonical JSON instead of text

    EXIT CODES:
        0  done; nothing needs review (check: no warning or blocking finding)
        1  done, with findings to review (check: any warning or blocking finding; all: blocking
           project diagnostics)
        2  usage or I/O error, or an invalid hints or register file

cli-help-slice =
    USAGE:
        logicproof slice [OPTIONS] <folder>

    Builds the scan dependence graph of a folder of exports linked into one project and prints,
    for each criterion, the ops and value sources it may depend on (outputs: backward slice;
    inputs: forward slice), how precise each part is, and shortest witness paths. It first says
    whether the project holds missing information (unresolved calls, variable-index writes,
    opaque code); each slice then lists the part of it that reaches the slice. Slices are
    written as they are computed. The result is evidence for review by a qualified person; it
    is not an approval.

    CRITERIA (at least one source, or --feeders):
        --criterion <ref>   A location, e.g. '"Tag"' or '"DB".member[3]' (repeatable)
        --kind <kind>       Kind of the --criterion locations: safety-output (default),
                            safety-input, standard-tag-read-by-safety, safety-domain-output
        --register <file>   Criteria of the confirmed safety functions of a register (JSON)
        --boundary          Criteria of the safety boundary ($boundary: K2 and K4)

    OPTIONS:
        --mode <mode>       ci, is or ci+refine (default ci+refine)
        --hints <file>      Model hints (OB kinds, F-runtime groups, F-I/O channels)
        --feeders           Also print the standard-to-safety feeder trace
        --witness           Print witness paths
        --no-kills          Analysis option analysis.kills = off (A-08)
        --max-graph-nodes <n>
                            Graph size limit analysis.max_counted_nodes: op and call-linkage
                            nodes (default 5000000, from 1000 to 100000000; ADR-0060). A value
                            other than the default is named in the output
        --is-clone-budget <n>
                            Budget of analysed block copies in the is mode,
                            analysis.is_clone_budget (default 5000000, from 1000 to 100000000)
        --json              Canonical JSON instead of text

    EXIT CODES:
        0  done
        1  done, with findings to review: a criterion location without node, a refinement that
           fell back to ci, an incomplete boundary (AN-02) or blocking project diagnostics
        2  usage or I/O error, invalid hints or register, a graph over
           analysis.max_counted_nodes, or an internal graph error (output written before the
           error is incomplete)

cli-help-diff =
    USAGE:
        logicproof diff [OPTIONS] <old-folder> <new-folder>

    Links each folder of exports into one project and lists the semantic changes between them:
    units, networks and ops are matched by identity, then signature, then similarity; comments,
    layout, UId renumbering and wire order are not changes. Each change names its categories
    (logic, parameter, timer-preset, wiring, io-address, interface, call-target, control-flow,
    order, attribute, hmi-access, added, removed, renamed, moved), restart-only and timing tags,
    and the old and new source references. The result is evidence for review by a qualified
    person.

    OPTIONS:
        --hints <file>      Model hints (OB kinds, F-runtime groups, F-I/O channels), both versions
        --json              Canonical JSON instead of text
        --cache <dir>       Result cache folder (default: the user's cache folder; see
                            `logicproof cache --help`)
        --no-cache          Neither read nor write the result cache
        --cache-max-mib <n> Size limit of the result cache (default 1024)

    EXIT CODES:
        0  done (with or without changes)
        1  done, with findings to review: blocking project diagnostics in either version
        2  usage or I/O error, invalid hints, or an internal error

cli-help-impact =
    USAGE:
        logicproof impact [OPTIONS] --register <file> <old-folder> <new-folder>

    Diffs the two folders (see `logicproof diff --help`) and flags, for each confirmed safety
    function of the register, whether the changes may affect it: affected, not affected or
    unknown. Unknown is never reported as not affected. Each verdict comes with the rule that
    decided it, the changes on the path and a shortest explanation path; qualifiers say when
    the effect is restart-only, timing-only, context-merged or coarse. The report also lists
    unchanged units on a path from a change to a function, F-units reached by a change but by
    no mapped output, inputs that start or stop reaching a function, and, once, the calls of
    unknown code that limit verdicts to unknown. The result suggests where to look; a qualified
    person decides.

    With --revalidation, LogicProof also suggests which validation tests of the register to
    re-run, with the rule and reason for every test (also for tests it does not suggest), plus
    wiring, response-time and restart checks, and flags functions that need revalidation but
    have no test. A qualified person decides the final scope.

    With --vendor-compare, LogicProof reconciles its changes with a list of changed blocks that a
    person typed from the vendor compare (format logicproof.vendor-compare/1; a LogicProof file,
    not a vendor format). Every difference is a blocking finding that needs a disposition. A
    know-how-protected block within the compare scope that the list does not name counts as
    unchanged for rule V4, and the report names this source. This output is not bound as
    evidence: to bind the list (its SHA-256, its content hash and who typed it) into a signed
    record, use `logicproof record --vendor-compare <file> --vendor-compare-typed-by <id>`.

    With --rules, LogicProof also runs the safety rule checks of rule set
    logicproof.safety-rules on the new version (see `logicproof rules list`): RC-01 HMI- or
    communication-writable location on a safety path (writability from the export or from
    external_access in the hints file), RC-02 bypass, muting or override signal written in
    standard code on a safety path, RC-03 safety data written by standard code, RC-04 timer
    preset change on a safety path. Rules flag patterns for review; they never change a verdict.
    A rule that lacks a fact it needs says "not checked" and why.

    OPTIONS:
        --register <file>         Safety-function register (JSON); only confirmed functions are used
        --hints <file>            Model hints (OB kinds, F-runtime groups, F-I/O channels), both versions
        --mode <mode>             ci, is or ci+refine (default ci+refine)
        --no-kills                Analysis option analysis.kills = off (A-08)
        --max-graph-nodes <n>     Graph size limit analysis.max_counted_nodes: op and
                                  call-linkage nodes (default 5000000, from 1000 to 100000000;
                                  ADR-0060). A value other than the default is named in the
                                  output
        --is-clone-budget <n>     Budget of analysed block copies in the is mode,
                                  analysis.is_clone_budget (default 5000000, from 1000 to
                                  100000000)
        --revalidation            Also suggest the revalidation scope (tests of the register)
        --vendor-compare <file>   Also reconcile with a typed vendor-compare list (JSON)
        --rules                   Also run the safety rule checks (rule set logicproof.safety-rules)
        --json                    Canonical JSON instead of text
        --cache <dir>             Result cache folder (default: the user's cache folder; see
                                  `logicproof cache --help`). A cached result is the same output
                                  for the same input files, options and LogicProof build
        --no-cache                Neither read nor write the result cache
        --cache-max-mib <n>       Size limit of the result cache (default 1024)

    EXIT CODES:
        0  done: every confirmed function is not affected (and, with the options above, nothing
           is suggested or flagged, the reconciliation has no finding and every rule was
           checked without a finding)
        1  done, with findings to review: a function is affected or unknown, the project is
           incomplete (calls of unknown code), a version has blocking diagnostics, a test or
           check is suggested or a function flagged, the reconciliation has a finding, or a
           rule has a finding or was not fully checked
        2  usage or I/O error, invalid hints, register or vendor-compare list, a graph over
           analysis.max_counted_nodes, or an internal graph error

cli-help-cache =
    USAGE:
        logicproof cache stats  [--cache <dir>]
        logicproof cache verify [--cache <dir>] [--fix]
        logicproof cache clear  [--cache <dir>]

    `logicproof diff` and `logicproof impact` can keep their results in a local cache, so that a
    run on the same input files with the same options and the same LogicProof build answers at
    once. The cache is off unless you give `--cache <dir>` or set LOGICPROOF_CACHE (`on` for the
    user's cache folder, or an absolute folder path).
    A cached answer is byte-for-byte the answer the analysis computes; any change to an input
    file, the register, the hints, an option or the LogicProof build is a new analysis. Every
    entry is checked (SHA-256) when it is read; a damaged entry is ignored and computed again.
    `record` and `verify` never use the cache.

    The cache holds analysis results derived from your project files. It stays on this computer.

    stats   number and size of the cached results
    verify  reads and checks every entry; --fix removes damaged entries
    clear   removes every cached result

    OPTIONS (also on `diff` and `impact`):
        --cache <dir>         cache folder (`diff`/`impact`: turns the cache on; `cache ...`:
                              default LOGICPROOF_CACHE's folder, else the user's cache folder,
                              e.g. $XDG_CACHE_HOME/logicproof or ~/.cache/logicproof on Linux,
                              %LOCALAPPDATA%\LogicProof\cache on Windows)
        --no-cache            `diff`/`impact`: neither read nor write the cache
        --cache-max-mib <n>   `diff`/`impact`: size limit after a write (default 1024 MiB)

    EXIT CODES:
        0  done
        1  `verify` found damaged entries
        2  usage error, or the cache folder cannot be read

cli-help-rules =
    USAGE:
        logicproof rules list [--json]
        logicproof rules check [--hints <file>] [--json] --register <file> <folder>
        logicproof rules check [--hints <file>] [--json] --register <file> <old-folder> <new-folder>

    list   Prints the rule set (id, version, content hash) and every rule with its version,
           severity, whether a finding needs a disposition (blocking) and what it needs. The
           specification of each rule is crates/lp-rules/RULES.md.
    check  Runs the rules on a folder of exports linked into one project (the new version).
           With two folders it also diffs them, so RC-04 (timer preset change on a safety path)
           can be checked; this is the rule section of `logicproof impact --rules`. Each finding
           names the rule, its version and severity, the safety function, the location, the op
           and source reference, and an explanation path. A rule that lacks a fact it needs
           says "not checked" and why; it never guesses. Writability for RC-01 comes from the
           export or from external_access in the hints file (crates/lp-safety/REGISTER_FORMAT.md).

    Rules flag patterns for review by a qualified person; they never change a verdict.

    OPTIONS:
        --register <file>   Safety-function register (JSON); only confirmed functions are used
        --hints <file>      Model hints, with optional external_access (HMI writability)
        --json              Canonical JSON instead of text
        --max-graph-nodes <n>
                            Graph size limit analysis.max_counted_nodes: op and call-linkage
                            nodes (default 5000000, from 1000 to 100000000; ADR-0060). A value
                            other than the default is named in the output
        --is-clone-budget <n>
                            Budget of analysed block copies in the is mode,
                            analysis.is_clone_budget (default 5000000, from 1000 to 100000000)

    EXIT CODES:
        0  done (list); check: every rule was checked and nothing was flagged
        1  check: a rule flagged something, a rule was not fully checked, or a version has
           blocking project diagnostics
        2  usage or I/O error, an invalid hints or register file, a graph over
           analysis.max_counted_nodes, or an internal error

cli-help-keygen =
    USAGE:
        logicproof keygen --out <prefix>

    Generates an Ed25519 key pair for signing evidence: <prefix>.key (private key, PKCS#8 PEM,
    file mode 0600 on Unix) and <prefix>.pub (public key, PEM). Existing files are never
    overwritten. Prints the key id (SHA-256 of the public key). Keep the private key secret: never
    commit it, mail it or paste it anywhere. Give the public key to whoever verifies records.

    EXIT CODES:
        0  key pair written
        2  usage or I/O error (for example a file already exists)

cli-help-record =
    USAGE:
        logicproof record [OPTIONS] --register <file> --reviewer <id> --decision <decision>
                          --reason <text> --at <time> --key <file> --out <file>
                          <old-folder> <new-folder>

    Runs the impact analysis of the two folders (as `logicproof impact`) and writes a signed
    change record: a DSSE envelope over an in-toto statement that binds, by SHA-256, every input
    file of both versions, the register and hints files, the tool and analysis versions, the
    options, the change set and the impact report, together with the reviewer's decision. The
    record is evidence for review; the decision is stated by the caller and not authenticated by
    this tool. The same inputs, decision and key give a byte-identical record.

    OPTIONS:
        --register <file>    Safety-function register (JSON); only confirmed functions are used
        --hints <file>       Model hints, both versions
        --mode <mode>        ci, is or ci+refine (default ci+refine)
        --no-kills           Analysis option analysis.kills = off
        --max-graph-nodes <n>
                             Graph size limit analysis.max_counted_nodes: op and call-linkage
                             nodes (default 5000000, from 1000 to 100000000; ADR-0060). A value
                             other than the default is named in the output
        --is-clone-budget <n>
                             Budget of analysed block copies in the is mode,
                             analysis.is_clone_budget (default 5000000, from 1000 to 100000000)
        --reviewer <id>      Who reviewed (a pseudonymous person id is recommended)
        --decision <d>       approved, rejected or needs-analysis
        --reason <text>      Why (required, not empty)
        --at <time>          When the decision was taken, RFC 3339 (e.g. 2026-12-16T09:30:00Z)
        --key <file>         Private key from `logicproof keygen`
        --out <file>         Record file to write (must not exist)
        --report-out <file>  Also write the impact report (canonical JSON) that the record binds
        --vendor-compare <file>
                             Also reconcile with a typed vendor-compare list (as `logicproof
                             impact --vendor-compare`) and bind the list into the record: its
                             SHA-256, its content hash and who typed it (binding schema 2)
        --vendor-compare-typed-by <id>
                             Who typed the vendor-compare list (required with --vendor-compare;
                             a pseudonymous person id is recommended; stated, not authenticated)
        --rules              Also run the safety rule checks (as `logicproof impact --rules`) and
                             bind the rule set and its finding ids into the record (binding
                             schema 3); rule findings flag for review and change no verdict

    With --max-graph-nodes or --is-clone-budget other than the defaults, the values are bound into
    the record (binding schema 4) and into the impact report; the defaults give the same record
    as without the options.

    EXIT CODES:
        0  record written
        2  usage or I/O error, invalid inputs or key, a graph over analysis.max_counted_nodes,
           or an internal error

cli-help-verify =
    USAGE:
        logicproof verify [OPTIONS] --pubkey <file> <record>

    Checks a change record offline and lists each check as ok, FAILED (with the reason) or
    skipped (with why it could not be run): the envelope form, the Ed25519 signature against the
    trusted public key, the record hash, and every hash that can be recomputed from the files
    given. With --old, --new and --register (and --hints if the record used hints) it re-runs the
    analysis with the recorded options (and the graph size settings of a binding schema 4
    record, ADR-0060) and compares project.sem, the change-set hash and the impact-report hash
    (with --vendor-compare too if the record used a vendor-compare list; with the safety rule
    checks if the record ran them, which needs the same rule set).
    With --approval it also checks an approval statement (approval/v3, /v2 or /v1, from
    lp-server) against the record: signature, the record file it names, the record hash and the
    decision; for approval/v3 with a re-run, also that every finding of the re-run analysis has
    the disposition the approval binds (ADR-0034).
    A valid signature shows that the record is unchanged since signing and who signed it;
    it does not show that the analysis is correct.

    OPTIONS:
        --pubkey <file>      Trusted public key (PEM)
        --old <folder>       Old version: compare every file with the record
        --new <folder>       New version: compare every file with the record
        --register <file>    Register file to compare
        --hints <file>       Hints file to compare
        --report <file>      Impact report file (from `record --report-out`) to compare
        --vendor-compare <file>
                             Vendor-compare list to compare (records that bound one)
        --approval <file>    Approval statement to check against the record (signed by the same key)

    EXIT CODES:
        0  every check that could be run passed
        1  a check FAILED: do not rely on the record
        2  usage or I/O error

cli-help-report =
    USAGE:
        logicproof report [OPTIONS] --out <file> <result-or-impact>

    Writes the change impact record of an analysis: identification, changes, impact verdicts with
    evidence paths, suggested revalidation scope, coverage and limits, decision and approvals, the
    regulation mapping (verbatim quotes only) and the hashes needed to reproduce it. The input is
    the result document of `logicproof impact --json` (with --revalidation for section D) or the
    impact report a change record binds (`record --report-out`). LogicProof flags and suggests;
    the record is evidence for a decision by a qualified person, not an acceptance.

    OPTIONS:
        --format <f>        html (default; one self-contained file, print-friendly), json
                            (canonical, language-free, schema logicproof.report/1), sarif
                            (SARIF 2.1.0) or pdf (not available in this version, ADR-0035)
        --lang <l>          en (default) or de: language of the HTML report and of the messages;
                            changes the presentation only, never a hash. Only this option sets
                            the report language (LOGICPROOF_LANG and the locale do not)
        --out <file>        File to write (must not exist)
        --record <file>     Signed change record (`logicproof record`); it must bind exactly
                            this impact report
        --approval <file>   Approval statement of that record (server); may be repeated
        --pubkey <file>     Trusted public key: check the record and approval signatures and
                            refuse on failure (without it they are read and marked "not checked")
        --old <folder>      Old version, for diagrams of the changed LAD/FBD networks
        --new <folder>      New version (with --old); both must be the analysed versions
        --hints <file>      Model hints used for the analysis (with --old/--new)

    EXIT STATUS:
        0  report written   2  usage, input or consistency error (nothing written)

cli-help-render =
    USAGE:
        logicproof render [OPTIONS] --unit <name> --network <n> <folder>
        logicproof render [OPTIONS] --unit <name> --network <n> <old-folder> <new-folder>
        logicproof render [OPTIONS] <old-folder> <new-folder>

    Draws a LAD/FBD network of a folder of exports as SVG (SCL/ST networks as text), or the old
    and new version of a network side by side with changed, added and removed elements marked by
    shape and text label. Without --unit and --network, lists the networks the change set names.
    The drawing is a presentation of the exports for review; it is not the vendor editor's view.

    OPTIONS:
        --unit <name>       Block name (or its identity key, as `logicproof diff --json` shows it)
        --network <n>       Network number (1-based)
        --lang <l>          en (default) or de: language of the drawing and of the messages.
                            Only this option sets the drawing language
        --hints <file>      Model hints (both versions)
        --table             Write the text alternative (one line per element) instead of SVG
        --out <file>        File to write (must not exist); default: standard output

    EXIT CODES:
        0  drawn (or, without --unit and --network, the networks listed)
        2  usage or I/O error, or no such block or network

cli-help-audit =
    USAGE:
        logicproof audit init <log> --pubkey <file> --actor <id> --at <time>
        logicproof audit append <log> --actor <id> --action <code> --object-type <type>
                         --object-id <id> --object-hash <sha256-hex> --at <time>
    {"                     ["}--details <json-file>]
        logicproof audit verify <log> [--checkpoint <file>] [--anchor-from <approval>]
    {"                     ["}--pubkey <file>] [--expect-head <seq>:<entry_hash>]
        logicproof audit checkpoint <log> --key <file> --at <time> --out <file>

    A hash-chained, append-only audit log file: one canonical JSON entry per line, each with the
    previous entry's hash. `init` writes the genesis entry naming the signing key; `append`
    checks the whole chain first and refuses to extend a broken log; `verify` names the first
    broken entry and, with a signed checkpoint (lp-server writes `audit.checkpoint` next to the
    log) or an approval statement that carries the log head (`--anchor-from`, lp-server
    approvals), also detects entries cut off the end or a rewritten log; both need --pubkey;
    `checkpoint` signs the current head. `--expect-head` checks that the log still holds the
    entry with that sequence number and entry hash: take it from a place the server's account
    cannot rewrite, such as lp-server's `audit checkpoint: head seq ...` lines in the system
    journal, to detect a whole data folder put back to an older, consistent copy (M8 re-check
    N-05). Actors should be pseudonymous ids, not names. Times are RFC 3339 and supplied by the
    caller.

    Actions: genesis (init only), import, mapping, disposition, record, decision, approval,
    release, export, reconciliation, role-change, checkpoint, restore, project-create,
    user-create, user-update, product-defect, comment, invalidation, test-record,
    serial-assign, retention, sso.login, sso.link, sso.unlink, sso.reauth, sso.refused,
    sso.request, sso.request-dismiss, store-import, store-migration.

    EXIT CODES:
        0  done; for verify: every check that could be run passed
        1  verify: a check FAILED; append/checkpoint: the existing log is broken
        2  usage or I/O error

cli-help-pack =
    USAGE:
        logicproof pack --release <spec.json> --key <private-key> --program <final-folder>
                        --out <folder | file.tar> [--hints <file>]
        logicproof pack --check --release <spec.json> --key <private-key>

    Builds the release evidence pack (PRD J5): elements EP-01 to EP-15 and EP-17, each file
    listed with its SHA-256 in manifest.json, and manifest.dsse.json, a statement signed with
    --key over the manifest and every file. The release specification (schema
    logicproof.release-spec/1, see docs/user-guide/release-pack.md) names the release data, the
    register, the serial assignments and, per change since the previous release, the signed
    change record, the approval (if any), the analysis result and the recorded tests. Paths in it
    are relative to the specification file.

    Before anything is written the release preconditions are checked: every change has an
    approved, verifiable record whose result belongs to it, every suggested test has a recorded
    result (none failed), the changes form one chain from the previous release to the final
    version, the vendor signatures were confirmed and the identification manifest is not empty.
    If one is not met, nothing is written and every missing item is listed. --check only runs
    these checks.

    --program is the export folder of the final version. Its files must be exactly the new
    version of the last change record. The programming-logic archive (EP-17) gets its SCL/ST
    text files, a drawing of every LAD/FBD network and the other export files as they are.

    --out writes a new folder (the pack) or, if it ends in .tar, a deterministic tar archive. The
    same inputs and key give byte-identical output. PDF is not produced (ADR-0035): every page is
    HTML and can be printed.

    EXIT CODES:
        0  pack written (or --check: every precondition met)
        1  a release precondition is not met: the missing items are listed, nothing is written
        2  usage or I/O error

cli-help-verify-pack =
    USAGE:
        logicproof verify-pack --pubkey <file> <pack-folder | pack.tar>

    Checks a release evidence pack offline: the signature of manifest.dsse.json against the
    trusted public key, the signed subjects against manifest.json, every file against the
    manifest (SHA-256 and size), files not listed, and the signed change records and approval
    statements inside the pack. Every check names the element (EP-xx) and file it covers. Use a
    public key obtained separately from the manufacturer; compare its key id with the one printed.

    EXIT CODES:
        0  every check passed
        1  a check FAILED: the pack is not as generated
        2  usage or I/O error

cli-help-verify-bundle =
    USAGE:
        logicproof verify-bundle --pubkey <file> <bundle-folder>

    Checks an offline release bundle before installation: the manifest's Ed25519 signature
    against the trusted public key, and every file of the folder against the manifest (nothing
    missing, nothing extra, SHA-256, size and executable bit). Use a logicproof binary you
    already trust (not the one inside the bundle being checked) and a public key received
    separately; compare its key id with the one printed here.

    EXIT CODES:
        0  every check passed
        1  a check FAILED: do not install this bundle
        2  usage or I/O error

cli-help-sign-bundle =
    USAGE:
        logicproof sign-bundle --key <file> --target <triple> --source-date-epoch <seconds>
    {"                           ["}--source-commit <id>] <bundle-folder>

    Release step: hashes every file of the bundle folder, writes SHA256SUMS and the signed
    manifest MANIFEST.dsse.json (a DSSE envelope over an in-toto statement listing every file
    with its SHA-256, size and executable bit, and the product version, target, source commit
    and SOURCE_DATE_EPOCH). The same files and key give byte-identical output. The folder may
    hold only regular files and folders. Use the release key handed over for this build; never
    a key stored in the repository.

    EXIT CODES:
        0  manifest written
        2  usage or I/O error (for example a manifest exists already, or a link in the folder)

