# LogicProof web app — English: finding dispositions, comments, notifications, sandbox report
# (ADR-0034). Loaded after web.ftl; keys must exist in every locale (NFR-070).
# Wording rules: POLICIES_DRAFT §6 (flags, suggests, evidence; never certifies or guarantees).

## Findings and dispositions (FR-040, FR-052, FR-054)

findings-heading = Findings and dispositions
findings-intro = Each finding below needs a disposition before the analysis can be sent to review or approved. LogicProof flags and suggests; the disposition and its justification are yours, and the approval binds them.
findings-progress = { $done } of { $total } findings dispositioned
findings-open = { $n ->
    [one] One blocking finding still needs a disposition.
   *[other] { $n } blocking findings still need a disposition.
}
findings-all-done = Every blocking finding has a disposition.
findings-none = This analysis has no findings that need a disposition.
findings-unreadable = The findings of this analysis could not be read, so it cannot be sent to review. The details are in the server log.
findings-show = Go to the findings
finding-source-reconciliation = Vendor compare difference
finding-source-verdict = Safety-function verdict
finding-source-rule = Rule check
finding-blocking = Blocking
finding-says = LogicProof:
finding-id = Finding id
finding-candidates = { $n ->
    [one] { $n } candidate explanation (suggested, never applied automatically)
   *[other] { $n } candidate explanations (suggested, never applied automatically)
}
finding-candidate-use = Copy into the justification
finding-candidate-use-label = Copy into the justification: candidate explanation { $n } for { $subject }
disp-current = Disposition
disp-none = No disposition yet.
disp-recorded = { $kind }, recorded by { $name }
disp-recorded-role = { $kind }, recorded by { $name } ({ $role })
disp-kind-confirmed = Change confirmed
disp-kind-not-relevant = Not relevant
disp-kind-product-defect = Product defect
disp-help-confirmed = The finding is correct and the change it shows is intended; the review and the re-tests cover it.
disp-help-not-relevant = The finding needs no action. Give a justification of at least one sentence.
disp-help-product-defect = LogicProof is wrong here, for example it missed a change the vendor compare lists. The audit log records a product-defect entry, which an administrator can export for the vendor.
disp-kind-rule-confirmed = Accepted deviation
disp-help-rule-confirmed = The rule flags correctly and the pattern is intended here. Give a justification of at least one sentence: why the deviation is acceptable and what covers it.
disp-help-rule-not-relevant = The flag is correct but needs no action here. Give a justification of at least one sentence.
disp-help-rule-product-defect = The rule flagged wrongly: LogicProof is wrong here. Say what is wrong. The audit log records a product-defect entry, which an administrator can export for the vendor.
findings-j3-summary = How these choices map to the review steps
findings-j3-agree = "Agree" is Change confirmed; on a rule finding it is Accepted deviation, with a justification of at least one sentence.
findings-j3-not-relevant = "Not relevant (reason)" is Not relevant, with a justification of at least one sentence.
findings-j3-needs-analysis = "Needs analysis" is not a disposition: send the analysis back with "Send back for more analysis" in the review panel.
findings-j3-product-defect = Product defect means that LogicProof is wrong here. Nothing is sent anywhere; an administrator can export these entries from the audit log for the vendor.
disp-legend = Disposition for { $subject }
disp-justification = Justification
disp-required = (required)
disp-optional = (optional)
disp-justification-help = A full sentence: at least { $min } characters and three words, at most 4000 characters ({ $n } entered).
disp-save = Record disposition
disp-saved = Disposition recorded for { $subject }.
disp-approved-warning = This analysis is approved. Changing a disposition withdraws the approval and returns the analysis to review; the audit log records what changed.
disp-cannot = You cannot record dispositions here:
disp-choose = Choose a disposition.

## Comments (FR-056)

cmt-heading = { $n ->
    [0] Comments
    [one] Comments ({ $n })
   *[other] Comments ({ $n })
}
cmt-none = No comments yet.
cmt-label = Comment on { $subject }
cmt-help = Plain text, at most 2000 characters. Mention a project member with @username: they get a notification in LogicProof (no e-mail is sent).
cmt-add = Add comment
cmt-added = Comment added.
cmt-mentions = Mentioned: { $list }

## Notifications (in-app only)

ntf-button = Notifications
ntf-button-unread = { $n ->
    [one] Notifications, { $n } unread
   *[other] Notifications, { $n } unread
}
ntf-heading = Notifications
ntf-none = No notifications.
ntf-mention = { $name } mentioned you in a comment on { $analysis }
ntf-open = Open { $analysis }
ntf-mark-all = Mark all as read
ntf-unread-item = Unread
ntf-close = Close notifications

## Analyzer sandbox report (ADR-0033 decision 2)

sbx-label = Analyzer sandbox
sbx-approval-label = Analyzer sandbox at approval
sbx-enforced = { $platform }, mode { $mode }: every core layer reported as enforced
sbx-degraded = { $platform }, mode { $mode }: reported as degraded ({ $gaps })
sbx-self-attested = Self-attested by the analyzer: the analysis process reports this itself, so a compromised analyzer could report anything here.
sbx-matches = Same layers and states as the server's own sandbox probe at start-up ({ $at }).
sbx-differs = Differs from the server's own sandbox probe at start-up ({ $at }): the analysis ran with a different sandbox than the server offered. Ask the administrator to check the server log.
sbx-layers = Layers reported
sbx-layer = { $name }: { $state }

## Approval: what it binds; withdrawn approvals (FR-054)

approval-statement = Approval statement
approval-statement-version = logicproof.approval/{ $v }
approval-dispositions = Dispositions bound
superseded-heading = Withdrawn approvals
superseded-item = Approved by { $name } at { $at }.
superseded-why = Withdrawn at { $when } by { $by } after a disposition changed (audit entry { $seq }).
superseded-why-rule-set = Withdrawn at { $when } because the server now runs another safety rule set than this analysis (audit entry { $seq }). Start a new analysis to check the change with the current rules.
history-invalidated = Approval withdrawn

## API error codes (ADR-0034)

error-disposition-missing = Some blocking findings have no disposition yet. Record a disposition for each one before the analysis is sent to review or approved.
error-disposition-kind = This disposition is not available for this finding. A change the vendor compare lists but LogicProof does not see cannot be confirmed: choose not relevant or product defect.
error-justification-missing = Enter a justification for this disposition.
error-justification-sentence = The justification must be at least one full sentence (the minimum length set by the policy, at least three words).
error-justification-invalid = The justification is too long (more than 4000 characters) or contains control characters.
error-comment-empty = Enter a comment.
error-comment-invalid = The comment is too long (more than 2000 characters) or contains control characters.
error-comment-limit = This analysis has reached the maximum number of comments.
error-finding-not-found = The finding does not exist in this analysis. Reload the page.
error-dispositions-changed = The dispositions changed after you loaded the page. Reload the page and check them before you approve.
error-four-eyes-disposition = Four-eyes rule: you recorded or last changed the disposition of a blocking finding in this analysis, so a different person must approve it.
error-rule-set-changed = This analysis ran another safety rule set than the server runs now, or none. It cannot be approved: start a new analysis.
error-audit-action-unknown = The audit export filter names an action the audit log does not know.
error-audit-query-invalid = The audit export request is not valid. Use no filter or action=<code>.
error-audit-broken = The audit log does not verify, so it is not exported. Run lp-server audit verify and see the operator guide.

## Safety rule checks in review (ADR-0038)

rules-heading = Safety rule checks
rules-intro = The rule checks flag code patterns on safety paths that need a person's attention. Each rule finding is listed below with the other findings and needs a disposition. A rule that was not checked, or only partly checked, can have missed something there: no finding is not evidence that the pattern is absent.
rules-not-run = The safety rule checks did not run for this analysis (it was made before they were part of every analysis). It cannot be approved on this server: start a new analysis.
rules-set-changed = The server now runs another safety rule set than this analysis. The analysis cannot be approved: start a new analysis to check the change with the current rules.
rules-not-full = { $n ->
    [one] One rule was not fully checked: see its status and reason in the table.
   *[other] { $n } rules were not fully checked: see their status and reason in the table.
 }
rules-caption = Check status per rule (rule set { $id }, version { $version })
rules-col-rule = Rule
rules-col-status = Status
rules-col-findings = Findings
rules-col-reason = Reason and what was not checked
rules-not-checked-list = Not checked:
rules-set-hash = Rule set content hash:
rule-finding-missing = The rule report of this analysis does not contain this finding. Reload the page; if it stays, the analysis result cannot be read.
rule-severity = Severity
rule-function = Safety function
rule-location = Location
rule-block = Block
rule-op = network { $network }, operation { $op }
rule-source = Source
rule-finding-id = Rule finding id
rule-path-label = Evidence path from { $location } to the safety function
review-policy-approver-dispositions = Under this policy the approver may not have recorded or last changed the disposition of any blocking finding.
review-policy-approver-dispositions-allowed = This site allows an approver who recorded or changed dispositions of blocking findings to approve (administrator setting, shown in the signed approval).

## Audit export for the vendor (Q-34-4)

audit-export-heading = Audit log export
audit-export-intro = Download the audit log as JSON Lines (one verified entry per line). Product-defect entries are where a reviewer said LogicProof is wrong. Nothing is sent automatically: review the file before you send it to the vendor, because it contains block names, people's ids and justifications.
audit-export-product-defects = Download product-defect entries
audit-export-all = Download the whole audit log
audit-export-note = Each download is itself recorded in the audit log.
