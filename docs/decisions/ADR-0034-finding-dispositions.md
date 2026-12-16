# ADR-0034: Finding dispositions, approval/3, comments and in-app notifications

- **Status:** Accepted (lead engineer, v1 build-out wave 1); the questions under "Open for the
  founder" are decided (see the addendum at the end; implemented with ADR-0038)
- **Date:** 2026-12-16
- **Deciders:** review-workflow engineer, under the founder's delegation of gate decisions
  (ADR-0021)
- **Related:** PRD FR-040, FR-052, FR-054, FR-056, FR-065, J3 step 5; ANALYSIS_SPEC.md AN-10;
  `crates/lp-impact/DESIGN_NOTES.md` RC-05; ADR-0027 condition 3 (approval/v2); ADR-0033
  decision 2 (sandbox report stays unsigned); `services/api/crates/lp-workflow/DESIGN_NOTES.md`
  WF-01..WF-09; `services/api/DESIGN_NOTES.md` API-16; `crates/lp-evidence/DESIGN_NOTES.md` EV-23

## Context

M7 shipped the four-eyes review of a whole analysis. PRD v1 also requires a decision per
finding: the record cannot be submitted while a finding lacks a disposition (FR-052, AN-10),
each vendor-compare difference is blocking until dispositioned with a reason (FR-040), a
vendor-listed change LogicProof missed is logged as a product defect (FR-040), a disposition
change after approval invalidates the approval (FR-054), and comments with in-app mentions are
kept in the record history (FR-056). Until now the reviewer had to write in the approval reason
how each reconciliation difference was resolved.

## Decisions

1. **Three disposition kinds: `confirmed`, `not-relevant`, `product-defect`.** Shown as
   "Change confirmed", "Not relevant", "Product defect".
   - `confirmed` is J3's *Agree*: the finding is correct and the change it shows is intended.
     Not offered for R1 (a change the vendor lists and LogicProof does not see cannot be
     "confirmed" as a LogicProof finding; it is either explained or a defect).
   - `not-relevant` needs a justification of at least one sentence (FR-052), checked on the
     server as: at least the policy's `min_reason_chars` (15) characters, at least three words
     containing a letter or digit, at most 4000 characters, no control characters except line
     feeds. "One sentence" is not otherwise defined in the PRD; this rule is our reading.
   - `product-defect` says LogicProof is wrong here. It needs a justification and writes a
     separate audit entry with action `product-defect` (FR-040), with priority `P0` when the
     finding is an R1 reconciliation difference, else `unrated`.
   - Every reconciliation finding (R1–R4) needs a justification whatever the kind ("dispositioned
     with a reason", FR-040). A `confirmed` verdict needs none.
   - J3's *Needs analysis* is not a disposition kind: it is the existing workflow action
     `needs-analysis` (the reviewer sends the whole analysis back). A finding that still needs
     analysis simply has no disposition yet, which blocks submission.
2. **Findings and their ids.** A finding is `{id, source, kind, subject, text, candidates,
   blocking}` with `source` ∈ {`reconciliation`, `verdict`, `rule`}:
   - `reconciliation`: each entry of `result.vendor_compare.findings` (R1–R4), always blocking
     (RC-05);
   - `verdict`: each entry of `result.impact.functions` whose verdict is not exactly
     `not affected` (`affected`, `unknown`, and any unexpected verdict string, fail-closed);
   - `rule`: reserved for the rule engine (FR-041); not produced yet.
   The id is `f-` + hex SHA-256 of the RFC 8785 canonical JSON of
   `{"content": <the finding object exactly as in the stored result>, "domain":
   "logicproof.finding-id/1", "source": <source>}` (`lp_evidence::finding_id`). The id depends
   only on content, so it is the same in the server, the CLI and any re-run of the same analysis
   (`ANALYSIS_VERSION` and canonical form unchanged), and it changes when the finding changes.
   Two findings with the same content make the result unreadable for review (fail closed).
3. **Who may disposition.** The analysis author (holding the Author role) or a holder of a
   reviewer role of the policy (Safety reviewer, Safety approver), in Draft, Needs analysis,
   In review and Approved; never an administrator (ADR-0011) and never on a Rejected analysis.
   Re-recording the same kind and justification is a no-op (no audit entry).
4. **Gate.** Submit and approve are refused with `409 disposition.missing` while any blocking
   finding lacks a disposition; the problem lists the finding ids (`findings`) and the detail
   names them; `actions.submit/approve.reason` says so in advance. Reject and Needs analysis
   stay possible. A result the server cannot read for findings refuses submission
   (fail closed).
5. **approval/3.** `logicproof.approval/3` (predicate type `<base>/approval/v3`) is
   `approval/2` plus a `dispositions` array: per finding `{finding_id, source, finding_kind,
   disposition, justification, by, role, at}`, sorted strictly by `finding_id`, `by` being the
   pseudonymous actor id (no names in signed files, ADR-0027 condition 3). The server signs v3
   only. The approver's request may carry `dispositions_sha256` (SHA-256 of the canonical
   `{"items": [...], "schema": "logicproof.dispositions/1"}`) as shown on the page; if it
   differs from the current list the server refuses with `409 dispositions.changed`, so it
   never signs dispositions the approver did not see. `verify_approval` and `logicproof verify
   --approval` keep accepting v1 and v2 unchanged; for v3 the CLI re-derives the findings from
   the re-run analysis and checks `approval.dispositions-complete` (every blocking finding has
   exactly one disposition, kinds allowed, justifications present, sources and kinds match).
   The change record (`change-record/1`) is unchanged.
6. **Invalidation (FR-054).** Recording or changing a disposition on an Approved analysis
   moves the approval to `superseded_approvals` with `invalidated {at, by, change:
   "disposition", finding_id, audit_seq}`, returns the status to In review, adds a history step
   `invalidated`, and writes an `invalidation` audit entry whose details state what changed
   (finding, subject, old and new disposition, old approver, `approval_sha256`, the approved
   `dispositions_sha256`). The old record and approval statement stay in the server's object
   store and their hashes stay in the audit log and in `superseded_approvals`; they remain valid
   signatures over what was approved then, but the download endpoints no longer serve them
   (`404 record.not-found` / `approval.not-found` until the next approval). A new approval needs
   the normal four-eyes path.
7. **Comments and notifications (FR-056).** Comments are plain text (1–2000 characters, no
   control characters except line feeds), at most 1000 per analysis, rendered as text in the UI.
   Each is a hash-chained `comment` audit entry (text and mentioned ids in the details) and
   shown from the stored state. `@username` mentions resolve only to enabled project members
   other than the writer; other names stay plain text (a comment does not reveal which accounts
   exist). Each mentioned user gets an in-app notification (excerpt ≤ 200 characters, newest
   200 kept per user); there is no e-mail (no mail server in v1). Notifications are listed only
   for projects the user still has a role in.
8. **Candidate explanations are offered, never applied (RC-05).** The UI lists them and offers
   "Copy into the justification"; nothing is recorded until the user records a disposition.
9. **New audit actions:** `disposition`, `product-defect`, `comment`, `invalidation`
   (`lp_evidence::audit::ACTIONS`: 19 codes after this decision; 22 since ADR-0040 added
   `test-record`, `serial-assign` and `retention`, 29 since ADR-0041 added the `sso.*`
   codes; corrected 2026-12-16). `disposition` already existed.

## Consequences

- Analyses that were In review before this change have no dispositions; they need them before
  approval (the gate applies to them too). Approved analyses are not touched.
- State gains `dispositions`, `comments`, `superseded_approvals` per analysis and
  `notifications`; all are omitted when empty, so older state files re-serialise byte-identically
  and their seal stays valid.
- An approver may also record dispositions. If the approver records the last missing
  disposition and approves, the author never saw it; the four-eyes rule applies to the
  approval, not to each disposition. See open question Q-34-2.
- The web app gains the findings section, the review-panel progress, comment threads, the
  notifications button and the sandbox report view (self-attested, ADR-0033 decision 2).

## Alternatives considered

- **Id = position in the result (`R1#0`)**: unstable across tool versions and meaningless
  outside one result. Rejected.
- **Id = SHA-256 of a hand-picked subset (kind + subject)**: two findings on the same block
  would collide, and a changed reason would keep the id while the content differs. Rejected.
- **Dispositions inside the change record**: the record is the analyzer's evidence; dispositions
  are people's decisions and belong to the approval. Putting them in the record would change
  `change-record/1` and the record hash the reviewer approves. Rejected.
- **Keep approval/2 and sign the dispositions in a separate file**: two files to keep together
  for one decision. Rejected.

## Open for the founder

- **Q-34-1** The PRD's J3 step 5 names *Agree / Not relevant / Needs analysis*; we ship
  *Change confirmed / Not relevant / Product defect* (decision 1). Confirm or change.
- **Q-34-2** Should a disposition recorded by the approver be reviewed by a second person
  before approval (stricter four-eyes per finding)?
- **Q-34-3** "At least one sentence" is implemented as ≥ 15 characters and ≥ 3 words. Confirm.
- **Q-34-4** The FR-040 product-defect entry stays in the customer's audit log; reporting it to
  the vendor needs a channel the customer controls (no telemetry). Define the export.

## Addendum (2026-12-16): founder decisions on Q-34-1..Q-34-4

Implemented with ADR-0038. Status of the open questions above: **decided**.

- **Q-34-1 Kind set: kept.** The kinds stay *Change confirmed / Not relevant / Product
  defect*. *Needs analysis* stays the workflow action that sends the analysis back
  ("Send back for more analysis"); it is not a disposition. The findings section has a help
  text that maps the PRD's J3 terms:
  - "Agree" → Change confirmed; on a rule finding → Accepted deviation (ADR-0038 decision 2);
  - "Not relevant (reason)" → Not relevant;
  - "Needs analysis" → the send-back action;
  - Product defect → LogicProof is wrong here.

  The help text is `findings-j3-*` in `locales/*/review.ftl`.
- **Q-34-2 Four-eyes per disposition: yes, by default.** The approver may not approve an
  analysis in which they recorded, or last changed, the disposition in force of any blocking
  finding (`four-eyes.disposition`, 403). "Recorded" means first recorded: a later change by
  someone else does not free the first recorder. An administrator can allow it with the
  server setting `approver_may_disposition: true`. The policy id is then
  `lp.four-eyes.approver-dispositions`, so the signed approval statement and the approval
  record name it, like the other policy fields. Policy version 2. lp-workflow WF-10.
- **Q-34-3 Sentence rule: kept.** "At least one sentence" means at least
  `Policy::min_reason_chars` (15) characters and at least 3 words that contain a letter or
  digit. This is LogicProof's reading of "one sentence". It is not a quoted standard, and it
  is documented in WF-04 and in the user guide.
- **Q-34-4 Product-defect reporting: no telemetry; manual export.** Product-defect entries
  stay in the customer's audit log. An administrator (or an Auditor) exports them through
  `GET /api/v1/audit/export?action=product-defect`, or through the link "Download
  product-defect entries" on the Users page. The export is a JSON Lines file of the verified
  log lines, and the export itself is an audit entry. The customer reviews the file and sends
  it to the vendor by hand. LogicProof sends nothing. API-17.
