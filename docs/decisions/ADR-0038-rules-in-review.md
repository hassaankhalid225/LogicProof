# ADR-0038: Safety rule checks in review: rule findings as dispositions, four-eyes per disposition, rule-set invalidation

- **Status:** Accepted (lead engineer, v1 build-out). The founder decisions on ADR-0034
  Q-34-1..Q-34-4 that this ADR implements are recorded in the ADR-0034 addendum.
- **Date:** 2026-12-16
- **Deciders:** rules-in-review integration work package, under the founder's delegation of
  gate decisions (ADR-0021)
- **Related:** PRD FR-041, FR-052, FR-054, J3 step 5, J4 step 4; ADR-0034 (dispositions,
  approval/3) and its addendum; ADR-0035 (reports); ADR-0036 (lp-rules, record-binding/3);
  `crates/lp-evidence/DESIGN_NOTES.md` EV-24, EV-25;
  `services/api/crates/lp-workflow/DESIGN_NOTES.md` WF-10..WF-12;
  `services/api/DESIGN_NOTES.md` API-17; `crates/lp-analyzer/DESIGN_NOTES.md` AZ-10;
  `crates/lp-report/DESIGN_NOTES.md` RP-12

## Context

ADR-0036 built the safety rule checks (`lp-rules`, rule set `logicproof.safety-rules`
2026.1, rules RC-01..RC-04) and record-binding/3, but only the CLI ran them, and only on
request. The server, the analyzer worker, the review workflow, the web app and the report did
not use them. FR-041 asks that each rule violation needs a disposition before approval.
FR-054 asks that a rule-set change invalidates approvals. ADR-0034 left four questions open
(Q-34-1..Q-34-4), and the founder has now decided them (see the ADR-0034 addendum).

## Decisions

1. **The rule checks run for every analysis.** `lp-analyzer` calls
   `lp_pipeline::analyse_with_rules` with the project's hints. The `external_access` facts of
   the hints file feed RC-01; without them RC-01 is *not checked* and says why. The stored
   result carries `impact.rules`, and the binding is record-binding/3. `ANALYSIS_VERSION` does
   not change: the rule section is an option of the same analysis version (ADR-0036), and the
   binding schema says whether it ran. The CLI path is unchanged: rules still run only with
   `--rules`, and the server tests compare the server's bytes against
   `logicproof impact --rules`.

2. **Rule findings are disposition findings; no new disposition kind.** `findings_of_result`
   reads `impact.rules.findings` (source `rule`, kind = rule id, subject = location, the
   finding's own `blocking`). The finding id follows ADR-0034 (`f-` and a hash of the
   canonical content), and the finding also carries its `RF-…` id, which record-binding/3
   lists. The three kinds stay. On a rule finding:
   - `confirmed` is shown as **"Accepted deviation"**: the flag is right and the pattern is
     intended. It needs a justification of at least one sentence (FR-041).
   - `not-relevant` means the flag is right but needs no action. It needs a sentence.
   - `product-defect` means the rule flagged wrongly. It needs a non-empty justification and
     writes a `product-defect` audit entry.

   *Why not an "accepted deviation" kind?* A fourth kind would change the approval/3
   vocabulary, so verifiers would need approval/4. It adds no information, because the
   finding's `source` already says that `confirmed` refers to a rule finding. *Why not
   `not-relevant`?* An accepted deviation is relevant: it is a known, intended pattern on a
   safety path. Calling it "not relevant" would misstate the reviewer's decision in the
   signed record. The label is display only (Fluent `disp-kind-rule-confirmed`). The signed
   value is `confirmed`, with source `rule`.

3. **Rules that are not fully checked are shown, not dispositioned.** A rule that is
   `partial` or `not-checked` is not a finding. The web findings section, the HTML report and
   SARIF show its status as glyph and text, with the reason and the list of what was not
   checked. A warning line counts such rules. SARIF gives each one an `open` result. So "not
   checked" is never hidden, but it does not block approval. *Open point:* a site may want a
   not-checked blocking rule to block approval too (for example, require hints with
   `external_access`). This needs a product decision, so it is not done here.

4. **Four-eyes per disposition (Q-34-2).** `lp-workflow` `Policy.approver_may_disposition`
   (default `false`). The approve action is refused with `four-eyes.disposition` (an
   authorisation violation, HTTP 403) when the approver is the person who first recorded,
   or the person who last changed, the disposition in force of a *blocking* finding.
   - The server keeps `first_by` with each disposition. A later change by someone else
     does not free the first recorder.
   - Dispositions of non-blocking findings do not count.
   - The admin switch is the server configuration key `approver_may_disposition: true`. With
     it, the policy id becomes `lp.four-eyes.approver-dispositions`, so the signed approval
     names the policy that allowed it. The policy version goes from 1 to 2. Verifiers already
     accept any policy id and version.
   - The approve audit entry records `approver_may_disposition` and the rule set.

5. **A rule-set change invalidates approvals (FR-054).** The server stores the rule set of
   each analysis (`rule_set`, from the binding).
   - At start-up, every approved analysis whose rule set is not the server's built-in one
     (including analyses with no rule set) is invalidated:
     - an `invalidation` audit entry by `lp-server` with `change: "rule-set"`,
       `from_rule_set` and `to_rule_set`;
     - status back to In review;
     - history step `invalidated`;
     - the approval moves to `superseded_approvals`;
     - a checkpoint.
   - Approval of such an analysis is refused with `rule-set.changed` (409): a new analysis is
     needed. The rule set is code, so it can only change with a new server version. Start-up
     is therefore the only moment it can change.
   - For this the server depends on `lp-rules` (only for `RuleSet::builtin()`). *Rejected
     alternative:* asking the analyzer for its rule set at start-up. The test fakes of the
     analyzer only answer `--version` and `sandbox-status`, and the rule set the analyzer
     embeds is the same crate at the same version.

6. **`logicproof verify --approval` checks rule dispositions against the re-run.** This needs
   no new code. Verify re-runs the analysis with the rules when the binding is schema 3, and
   `check_dispositions` derives the rule findings from the re-run like every other finding.
   A rule disposition with an empty justification fails `approval.dispositions`.

7. **Localisation after hashing.** The hashed rule report keeps the engine's English
   message. Rule titles, statuses, severities, evidence labels and messages are rendered
   from the rule id and the finding's parameters (location, function, block) by
   `locales/{en,de}/rules.ftl`. The web app and the report share this file, and it is listed
   in `lp_i18n::SOURCES`. A message is rendered only when every parameter it uses is present.
   The English engine text is always shown next to it with `lang="en"`. An unknown rule shows
   its id ("not known to this version").

8. **Product-defect export (Q-34-4).** `GET /api/v1/audit/export[?action=<code>]` (admin or
   Auditor) returns the verified audit log as JSON Lines, byte for byte the log lines,
   optionally only one action. The export is itself audited (`export`, with filter and
   count). The admin page offers "Download product-defect entries"
   (`action=product-defect`). Nothing is sent anywhere. The admin sends the file to the
   vendor by hand. Errors: `audit.action-unknown`, `audit.query-invalid` (422),
   `audit.broken` (409).

9. **Report.** The report shows the rule set, the per-rule results and the rule findings in
   HTML, JSON and SARIF. It also shows the dispositions an approval/3 binds (on rule
   findings, "Accepted deviation"). Template `lp-report/2`, RP-12.

## Consequences

- Every new server analysis has rule findings to disposition when a rule flags something.
  With the press fixture, that is one RC-03 finding (`"SafeData".release`, written by
  standard code).
- **Approved analyses made before this version, without rule checks, are invalidated at the
  first start of this version.** This is intended (J4 step 4: a rule-set change invalidates
  approvals), but operators must expect it. The audit log and the history say why. The
  operator guide documents it.
- The policy label of new approvals is `lp.four-eyes.default@2`. Older approvals keep `@1`.
- An approver who dispositioned a blocking finding can no longer approve by default. Small
  sites with one safety engineer must either have a second approver or set the switch. The
  switch is visible in every signed approval.

## Alternatives considered

- **A fourth kind `accepted-deviation`**: rejected (decision 2).
- **Make not-checked rules blocking findings**: rejected for v1 (decision 3). It would block
  every project without writability facts, and the remedy (hints) is outside the review.
- **Invalidate on rule-set change lazily, when the analysis is next read**: rejected. The
  status shown in lists and dashboards would be wrong until someone opens the analysis.
- **Keep per-disposition four-eyes in the web only**: rejected. The server must enforce what
  the signed record states.

## Residual risks

- The policy switch `approver_may_disposition` is server configuration. Changing it is not an
  audit event. The signed approval states the policy in force, but there is no record of when
  the switch changed.
- The audit export contains block names, pseudonymous ids and justifications. The UI says to
  review the file before sending it. LogicProof cannot enforce that.
- Rule titles and messages are LogicProof's own wording. No regulation or vendor text is
  quoted, and nothing in them is UNVERIFIED. The rules are heuristics (ADR-0036, RULES.md
  §3).
