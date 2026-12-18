# LogicProof change impact record — English (lp-report, ADR-0035). Keys must exist in every
# locale (NFR-070). Structure: PRD §8.3 sections A–H. Wording rules: POLICIES_DRAFT §6 (flags,
# suggests, evidence). Quoted regulation and vendor text is not translated here: it is kept
# verbatim in the code with its source (lp-report `regulation.rs`).

report-title = Change impact record
report-subtitle = LogicProof analysis of a PLC program change
report-toc = Contents
report-notice-heading = Decision support
report-notice = LogicProof is a decision-support tool. It flags changes, suggests which safety functions they may affect and which tests to repeat, and records the evidence for these suggestions. Qualified people decide. This record does not replace the vendor compare, the safety printout or the functional tests.
report-yes = yes
report-no = no
report-none = None.
report-not-recorded = not recorded
report-quoted-en = Quoted in English from the source; the source is named below the quote.

## Section headings (PRD §8.3)

report-sec-a = A. Identification
report-sec-b = B. Changes
report-sec-c = C. Impact analysis
report-sec-d = D. Revalidation scope
report-sec-e = E. Classification
report-sec-f = F. Coverage and limits
report-sec-g = G. Decision and approvals
report-sec-rules = Rule checks
report-sec-dispositions = Dispositions of findings
report-sec-h = H. Disclaimer
report-sec-reg = Annex 1: Where this record can serve as evidence
report-sec-repro = Annex 2: Reproducibility

## A. Identification

report-a-intro = The analysed versions are identified by hashes computed by LogicProof. Vendor signatures (F-signatures, collective signatures) are not in the export files (limitation L7): confirm them from the safety printout.
report-field-analysis-version = Analysis version
report-field-mode = Analysis mode
report-field-limits = Graph size settings (not the defaults)
report-field-old-sem = Old version (project hash)
report-field-new-sem = New version (project hash)
report-field-register-hash = Safety-function register (hash)
report-field-impact-hash = Impact report (analysis hash)
report-field-impact-sha256 = Impact report (SHA-256 of the canonical file)
report-field-diff-hash = Change set (hash)
report-field-revalidation-hash = Revalidation scope (hash)
report-field-vendor-compare-hash = Reconciliation (hash)
report-field-input-sha256 = Input file given to the report (SHA-256)
report-field-tool-version = LogicProof version that ran the analysis
report-field-catalogue = Instruction catalogue
report-field-ruleset = Rule set
report-ruleset-none = none (rule checks are not part of this analysis)
report-field-old-snapshot = Old version (snapshot of the input files)
report-field-new-snapshot = New version (snapshot of the input files)
report-field-files = { $count ->
    [one] 1 file
   *[other] { $count } files
 }
report-field-blocking = Blocking intake problems
report-field-hints-sha256 = Hints file (SHA-256)
report-field-register-sha256 = Register file (SHA-256)
report-a-versions-from-record = Versions and input snapshots are taken from the signed change record.
report-a-versions-no-record = No change record is part of this report, so the tool and catalogue versions of the analysis run are not stated here; the analysis version above is part of the analysed result.

## B. Changes

report-b-step-source = Siemens acceptance of changes (§11.10), step 1, paraphrased (the exact wording is UNVERIFIED):
report-b-step = Determine the changes made to the safety program.
report-b-authority = The vendor compare is the authority for what has changed. The LogicProof change list below is compared with it where a typed vendor-compare list was supplied (reconciliation).
report-b-summary = { $changes } changes ({ $informational } of them informational) in { $units } units; { $unchanged } units unchanged.
report-change-heading = Change { $n }: { $element }
report-field-change-id = Change id
report-field-categories = Categories
report-field-source = Source location
report-field-semantic = Boolean function
report-semantic-yes = changed
report-semantic-no = unchanged (layout or text only)
report-semantic-unknown = not classified
report-field-edits = Edits
report-diff-legend = Removed text is struck through and marked [- -]; added text is underlined and marked {"{"}+ +{"}"}. Lines start with − (old) or + (new).
report-diff-none = No text to compare for this change.
report-col-old = Old
report-col-new = New
report-recon-heading = Reconciliation with the vendor compare
report-recon-none = No typed vendor-compare list was supplied, so no reconciliation was done. Compare the change list with the vendor compare by hand.
report-recon-clean = The reconciliation found no differences between the vendor-compare list and the LogicProof change list.
report-recon-blocking = { $count } blocking findings: resolve them before you rely on this record.
report-col-kind = Kind
report-col-subject = Subject
report-col-text = Text
report-col-blocking = Blocking
report-diagrams-heading = Changed networks
report-diagrams-none = This report contains no network diagrams. Diagrams need the project exports (logicproof report --old … --new …).
report-diagrams-text-only = None of the changed networks is a LAD or FBD network, so there is no diagram to draw. Changes in text networks (such as SCL) are shown as line diffs above, in the change list.
report-diagrams-text-also = Changes in text networks (such as SCL) are not drawn: they are shown as line diffs above, in the change list.
report-diagram-table = Text alternative: elements of the diagram
report-col-side = Side
report-col-element = Element
report-col-detail = Detail
report-col-mark = Mark

## C. Impact analysis

report-c-step-source = Siemens acceptance of changes (§11.10), step 2:
report-c-summary = { $affected } affected, { $unknown } unknown, { $notaffected } not affected.
report-c-lang-note = Reasons and evidence paths are produced by the analysis in English, so that they are identical in every report language.
report-c-unknown-note = Unknown means that the analysis could not decide. It never means "not affected".
report-col-function = Safety function
report-col-verdict = Verdict
report-col-rule = Rule
report-col-reason = Reason
report-col-path = Evidence path
report-verdict-affected = Affected
report-verdict-unknown = Unknown
report-verdict-not-affected = Not affected
report-path = { $side }, { $hops ->
    [one] 1 step
   *[other] { $hops } steps
 }
report-path-none = no path
report-field-qualifiers = Qualifiers
report-field-changes = Changes
report-unchanged-affected-heading = Unchanged blocks on an evidence path
report-col-unit = Block
report-col-functions = Safety functions

## D. Revalidation scope

report-d-step-source = Siemens acceptance of changes (§11.10), step 3:
report-d-none = This result has no revalidation scope (run the analysis with --revalidation).
report-d-note = LogicProof suggests this scope. People decide the final test scope, run the tests outside LogicProof and record the results. The wiring test is not part of this suggestion.
report-d-summary = { $suggested } tests suggested, { $notsuggested } not suggested; { $items } further items, { $flags } flags.
report-col-test = Test
report-col-title = Title
report-col-suggested = Suggested
report-d-items = Further items to consider
report-d-flags = Flags

## E. Classification

report-e-text = LogicProof does not record the change classification in this version. Record the change reason, the requester and the answers to the fixed questions (risk assessment update, substantial modification, update of the instructions) in your change process.

## F. Coverage and limits

report-f-unresolved = { $count } calls of unknown code limit the verdicts.
report-f-calls = Calls of unknown code
report-f-not-analysed = Not analysed
report-f-unmapped = Changes not mapped to the analysis
report-f-reached-no-output = Changes that reach no output of a safety function
report-f-not-called = Changes in code that is not called
report-f-limitations = Known limitations of this version (PRD §9.2)
report-lim-L1 = Know-how-protected blocks are opaque; functions behind them may be unknown.
report-lim-L2 = Scan model: inputs read at scan start, outputs written at scan end; immediate I/O access is widened.
report-lim-L3 = Task model: preemption is assumed possible between any tasks (over-approximation).
report-lim-L4 = No timing analysis; preset changes are flagged as timing changes.
report-lim-L5 = Indirect addressing is treated as a region-level "may write" (widening).
report-lim-L6 = Unsupported or unknown instructions are widened and listed as coverage gaps.
report-lim-L7 = F-signatures are not in export files; identity relies on human confirmation from the safety printout.
report-lim-L8 = Hardware configuration and F-I/O parameters are only seen if present in the exports; the vendor compare stays the authority.
report-lim-L9 = HMI and OPC UA projects are not parsed; external write paths are only known where exported or listed.
report-lim-L10 = No slicing across CPUs; safety communication tags are treated as I/O boundaries.
report-lim-L11 = Drive-integrated safety functions are out of scope.
report-lim-L12 = Behaviour on cold or warm restart is not analysed; changes of initial values or retain flags are flagged.
report-lim-L13 = The semantic comparison covers Boolean logic only; arithmetic and timer changes are listed as changed (not classified).
report-lim-L14 = Rockwell facts are partly unverified; lower confidence for Rockwell projects.
report-lim-L15 = Verdicts depend on the safety-function mapping that the customer confirms.
report-lim-L16 = Not a substitute for the vendor compare, the safety printout, the functional test or the wiring test.

## G. Decision and approvals

report-g-none = No decision or approval is part of this report.
report-g-record = Signed change record
report-g-sig-verified = Signature checked with the trusted key { $key }: valid.
report-g-sig-not-checked = Signature not checked (no public key given). Check it with: logicproof verify.
report-g-record-consistent = The record binds exactly the impact report shown in this report (SHA-256 and analysis hash match).
report-g-reviewer-note = The command line does not authenticate the reviewer named in a change record; an approval statement records an approver authenticated by the server.
report-field-reviewer = Reviewer
report-field-decision = Decision
report-field-reason = Reason
report-field-at = Time
report-field-role = Role
report-field-policy = Four-eyes policy
report-field-reauth = Re-authentication
report-field-audit-anchor = Audit log position
report-field-record-hash = Record hash
report-field-file-sha256 = File (SHA-256)
report-field-key = Signing key
report-decision-approved = approved
report-decision-rejected = rejected
report-decision-needs-analysis = needs more analysis
report-g-approval = Approval { $n }
report-g-workflow = Review on the LogicProof server
report-field-title = Title
report-field-status = Status
report-field-author = Author
report-field-created = Created
report-col-at = Time
report-col-actor = Person
report-col-action = Action
report-col-role = Role
report-col-status = Status

## Optional sections (FR-041 rule checks, per-finding dispositions)

report-col-result = Result
report-col-finding = Finding
report-col-disposition = Disposition
report-col-by = By
report-col-findings = Findings
report-col-not-checked = Not checked
report-col-source = Source
report-col-justification = Justification
report-rules-intro = The rule checks flag code patterns on safety paths that need a person's attention (FR-041). Every rule finding needs a disposition before approval. A rule that was not checked, or only partly checked, can have missed something there: no finding is not evidence that the pattern is absent.
report-rules-set = Rule set
report-rules-not-full = { $count ->
    [one] One rule was not fully checked: see its status and reason below.
   *[other] { $count } rules were not fully checked: see their status and reason below.
 }
report-rules-findings = { $count ->
    [one] 1 rule finding
   *[other] { $count } rule findings
 }, { $blocking } of them blocking (they need a disposition before approval).
report-rules-no-findings = The rules that were checked flagged nothing.
report-rule-finding-heading = Rule finding { $n }: { $rule }, { $title }
report-field-rule-finding-id = Rule finding id
report-field-finding-id = Finding id (for dispositions)
report-field-severity = Severity
report-field-function = Safety function
report-field-location = Location
report-field-block = Block
report-field-message = Finding
report-field-evidence-path = Evidence path
report-field-disposition = Disposition
report-disp-intro = The dispositions below are bound by the signed approval statement (approval/3). LogicProof flags; the disposition and its justification are the reviewer's decision.
report-disp-confirmed = Change confirmed
report-disp-not-relevant = Not relevant
report-disp-product-defect = Product defect (LogicProof is wrong here)
report-disp-accepted-deviation = Accepted deviation
report-disp-none = No disposition is bound by an approval in this report.
report-source-reconciliation = Reconciliation
report-source-verdict = Impact verdict
report-source-rule = Rule check

## H. Disclaimer (PRD §8.3 H, verbatim)

report-h-text = This record supports the acceptance procedure of the PLC vendor. It does not replace the vendor compare, the safety printout or the functional tests, and it is not an acceptance or a certification.

## Annexes

report-reg-intro = LogicProof never meets a requirement by itself. The column "Still required" names what the machine or the manufacturer must still do. Quotes are from the English official text.
report-col-anchor = Source
report-col-quote = Quote
report-col-role-lp = What this record contributes
report-col-still = Still required
report-reg-mr-5-role = Records engineering-side evidence of a modification of the safety program: change set, hashes, decision.
report-reg-mr-5-still = The machine must collect evidence of interventions itself, protected against corruption.
report-reg-mr-3-role = Records hashes that identify the analysed versions.
report-reg-mr-3-still = Identification of the software on the product itself.
report-reg-rec-26-role = Suggests which safety functions are affected and which are not, with evidence paths.
report-reg-rec-26-still = The engineer decides which parts need re-testing.
report-reg-a4-g-role = Can be filed with the reports of the examinations carried out.
report-reg-a4-g-still = Reports of the tests that were actually carried out.
report-reg-sie-role = Sections C and D give the suggested input for steps 2 and 3.
report-reg-sie-still = Validation and acceptance by the engineer, signed in the vendor procedure.
report-repro-text = Running the same LogicProof version on the same inputs gives the same analysis hashes. The report language changes no hash: the report JSON is identical for every language.
report-field-report-sha256 = Report JSON (language-independent, SHA-256)
report-field-generator = Report produced by
report-field-template = Report template
report-field-render = Diagram renderer
report-field-language = Report language
report-footer = LogicProof { $version } · template { $template } · language { $lang } · report JSON SHA-256 { $hash }
