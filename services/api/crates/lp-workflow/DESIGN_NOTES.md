# lp-workflow — design notes

Pure review-workflow rules of lp-server: status transitions, the four-eyes policy
(`services/api/DESIGN_NOTES.md` API-07) and, since ADR-0034, per-finding dispositions and
comments (`src/review.rs`). No I/O, no clock, no storage: the server derives the inputs, asks
these functions what is allowed, and records what happened in the audit log. Every rule the
UI shows comes from here through the server (`actions.*.allowed/reason`).

## Decisions

**WF-01 Violations, not booleans.** Every check returns the complete, sorted list of
[`Violation`]s with stable codes (`Violation::code`); empty means allowed. The server returns
them all at once (`violations` in the problem) so a form can mark every field in one round
trip. New codes (ADR-0034): `disposition.missing`, `disposition.kind`,
`justification.missing`, `justification.sentence`, `justification.invalid`,
`comment.empty`, `comment.invalid`. Server-only codes around them: `dispositions.changed`,
`comment.limit`, `finding.not-found` (services/api API-16).

**WF-02 Findings are generic.** A finding is `lp_evidence::Finding {id, source, kind,
subject, text, candidates, blocking}`; sources `reconciliation` (R1–R4 of the vendor-compare
reconciliation, always blocking, RC-05), `verdict` (every safety function whose verdict is not
exactly `not affected`; an unexpected verdict string is a finding, fail-closed) and `rule`
(reserved for the rule engine, FR-041). The workflow never looks inside the result: it gets
`Subject::undispositioned` (the number of blocking findings without a disposition) and the
finding itself for kind and justification rules. A result that cannot be read for findings
makes the server refuse submission (fail closed, API-16).

**WF-03 Stable finding id.** `lp_evidence::finding_id`: `f-` + SHA-256 hex of the canonical
JSON of `{"content": <finding object as in the result>, "domain": "logicproof.finding-id/1",
"source": <source>}`. Same content → same id in the server, the CLI and a re-run (property
`ids_from_a_result_are_stable`); any change of the finding changes the id. Duplicate content
in one result is an error (ADR-0034 decision 2).

**WF-04 Disposition kinds** (`allowed_kinds`, `check_disposition`). `confirmed`,
`not-relevant`, `product-defect`. R1 cannot be `confirmed`. `not-relevant` needs one sentence
(`is_sentence`: at least `Policy::min_reason_chars` characters and `MIN_SENTENCE_WORDS` (3)
words containing a letter or digit); `product-defect` and every reconciliation disposition
need a non-empty justification; at most `MAX_JUSTIFICATION_CHARS` (4000) characters, no
control characters except line feeds. PRD J3 step 5's *Needs analysis* is the workflow action,
not a kind (ADR-0034 decision 1; kept by the founder, ADR-0034 addendum Q-34-1). The sentence
rule is LogicProof's reading of "one sentence", not a quoted standard (Q-34-3, kept).
Rule findings (source `rule`, ADR-0038): every kind needs a justification; `confirmed`
("Accepted deviation") and `not-relevant` need a sentence (`sentence_required`), so an
accepted deviation is always explained (FR-041).

**WF-05 Who may disposition** (`disposition_availability`, `disposition_role`). The author
(acting as Author) or a holder of one of the policy's reviewer roles; never a global admin;
not on a Rejected analysis. Allowed in Draft, Needs analysis, In review and Approved. The role
acted in is recorded with the disposition and signed in approval/3.

**WF-06 The gate** (`availability`). `Subject::undispositioned > 0` adds
`Violation::Dispositions` to Submit and Approve only; Reject and Needs analysis stay possible
(a reviewer can always send an analysis back). The server answers `409` with the finding ids.

**WF-07 Invalidation** (`after_disposition_change`). A disposition recorded or changed on an
Approved analysis returns it to In review and reports that the approval must be invalidated
(FR-054). Any other status is unchanged. Re-recording the same kind and justification is not a
change (the server does nothing, logs nothing).

**WF-08 Comments** (`comment_availability`, `check_comment`, `mentions`). Author, reviewer
or approver roles, in every status (comments are history); never admins. Plain text, 1 to
`MAX_COMMENT_CHARS` (2000) characters after trimming, no control characters except line feeds.
`mentions` extracts `@name` tokens (`[A-Za-z0-9._-]{1,64}`, not preceded by a name character
or `@`, a trailing `.` dropped, lowercased, sorted, unique); the server keeps only enabled
project members other than the writer and notifies them in-app (no e-mail).

**WF-09 Tests.** Unit tests in `src/lib.rs` and `src/review.rs`; property tests in
`tests/properties.rs` (proptest, 512 cases of random findings and random action sequences
by author, reviewer and approver): P1 neither submission nor approval is possible while a
blocking finding has no disposition; P2 a disposition recorded or changed on an approved
analysis always invalidates the approval and returns it to In review, in every other status
the status stays; P3 whenever the analysis is approved, the dispositions in force are exactly
those the approval saw. Plus: finding ids derived twice from one result are equal and well
formed, and one deterministic scenario reaches approval and invalidation (the properties are
not vacuous). Server integration tests: `services/api/tests/api.rs`
(`dispositions_gate_submission_and_are_bound_into_the_approval`,
`comments_mentions_and_notifications`).

**WF-10 Four-eyes per disposition** (`Policy::approver_may_disposition`,
`review::dispositioned_by`, `Violation::DispositionedByApprover`; ADR-0034 addendum Q-34-2,
ADR-0038 decision 4). `Subject::dispositioned_by` lists the people who first recorded or
last changed the disposition in force of a *blocking* finding (sorted, unique; the server
keeps `first_by`). Unless the policy allows it, the approver must not be among them:
`four-eyes.disposition`, an authorisation violation (403). `Policy::site(true)` allows it and
names the policy `lp.four-eyes.approver-dispositions`, so every signed approval states which
rule applied. `POLICY_VERSION` is 2 (the label is `lp.four-eyes.default@2`).

**WF-11 Rule-set change** (`Subject::rule_set_changed`, `Violation::RuleSetChanged`;
ADR-0038 decision 5, FR-054). An analysis that ran another rule set than the server's
(or none) cannot be approved: `rule-set.changed` (409). Submit, reject and send-back stay
possible. The invalidation of approvals made under an older rule set is the server's (API-17).

**WF-12 Tests for WF-10, WF-11.** Unit tests in `src/lib.rs` and `src/review.rs`
(`dispositioned_by` only counts blocking findings; the approver is refused, the site policy
allows it; the rule-set violation). Property tests: P4 under the default policy the approver
is refused exactly when they first recorded or last changed a disposition of a blocking finding,
under `Policy::site(true)` never for that reason; P5 an accepted deviation (rule + confirmed)
is never stored without a sentence. The deterministic scenario includes an RC-03 finding, the
approver's refusal and a relaxed approval. Server tests: `services/api/tests/api.rs`
`an_approver_who_dispositioned_a_blocking_finding_cannot_approve`,
`the_site_switch_allows_it_and_product_defects_are_exported_by_hand`,
`a_rule_set_change_withdraws_approvals_at_start_up`.

## Open questions

- Q-34-1..Q-34-4 in ADR-0034 are decided (addendum; WF-04, WF-10, API-17).
- Should a blocking rule that was not checked (for example RC-01 without writability facts)
  block approval? Not in v1 (ADR-0038 decision 3).
