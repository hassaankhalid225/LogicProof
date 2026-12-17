# LogicProof safety rule checks — English (lp-rules rule set logicproof.safety-rules, ADR-0038).
# Shared by the web review page and the report (lp-report). Keys must exist in every locale
# (NFR-070). Titles and messages are rendered from the finding's rule id and parameters AFTER
# hashing: the hashed rule report keeps the engine's English message, shown next to these.
# Wording rules: POLICIES_DRAFT §6 (flags, suggests, evidence; never certifies or guarantees).

## Rule titles (rule set 2026.1)

rule-RC-01-title = HMI- or communication-writable location on a safety path
rule-RC-02-title = Bypass, muting or override signal written in standard code on a safety path
rule-RC-03-title = Safety output or safety data written outside the safety program
rule-RC-04-title = Timer preset change on a safety path
rule-unknown-title = Rule { $rule } (not known to this version of LogicProof)

## Finding messages (parameters: location, function, unit)

rule-RC-01-message = { $location } can be written from outside the PLC (HMI, SCADA or a communication partner) and reaches an output of { $function }. An external write may happen at any time.
rule-RC-02-message = { $location } looks like a bypass, muting or override signal and is written in standard code ({ $unit }), on a path to an output of { $function }.
rule-RC-03-message = { $location } is written by standard code ({ $unit }), outside the safety program.
rule-RC-04-message = A timer preset changed ({ $location }) on a path to an output of { $function }. Timing is outside the analysis model: check the response time.

## Check status per rule (RULES.md §1.3)

rule-status-checked = Checked
rule-status-partial = Partly checked
rule-status-not-checked = Not checked
rule-status-help-checked = The rule was checked everywhere it applies.
rule-status-help-partial = Some parts could not be checked; they are listed. No finding there is not evidence that the pattern is absent.
rule-status-help-not-checked = The rule could not be checked at all; the reason says why. No finding is not evidence that the pattern is absent.

## Severity and evidence

rule-severity-high = High
rule-severity-medium = Medium
rule-severity-low = Low
rule-evidence-writable = Writable from
rule-evidence-channel = Written through (declared)
rule-evidence-declared-in = Declared in
rule-evidence-matched = Matched name
rule-evidence-written = What is written
rule-evidence-old = Old value
rule-evidence-new = New value
rule-path-widened = The path passes a widened construct: the dependence is possible, not shown precisely.
rule-engine-message = Engine text (English, as hashed)
