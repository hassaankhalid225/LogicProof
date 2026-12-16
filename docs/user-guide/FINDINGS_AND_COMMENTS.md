# Findings, dispositions and comments

This page explains how to record a decision for each finding of a change analysis, how to
discuss a finding with colleagues, and what the approval binds. LogicProof flags findings and
suggests explanations; the decision and its justification are yours. LogicProof is decision
support, not a certifier.

Background: ADR-0034 (`docs/decisions/ADR-0034-finding-dispositions.md`, with the addendum
on Q-34-1..Q-34-4) and ADR-0038 (`docs/decisions/ADR-0038-rules-in-review.md`, safety rule
checks in review).

## What a finding is

The analysis page lists the findings under **Findings and dispositions**. There are three
kinds:

- **Vendor compare difference.** The analysis used a typed vendor-compare list, and LogicProof
  and the list differ (R1 to R4 in the reconciliation section). Every difference is blocking.
- **Safety-function verdict.** A safety function is *Affected* or *Unknown*. Functions that are
  *Not affected* are not findings.
- **Rule check.** A safety rule check (RC-01 to RC-04) flags a code pattern on a safety path,
  for example safety data written by standard code. The card shows the rule and its title,
  the severity (glyph and text), the location, the block, the source line, the facts the rule
  found, the evidence path as a numbered list, and the analysis's own English text. All rules
  in the current set are blocking. See [Safety rule checks](safety-rule-checks.md).

Above the cards, **Safety rule checks** lists every rule with its status: *Checked*, *Partly
checked* or *Not checked*, with the reason and what was not checked. A rule that was not
checked is not a finding and needs no disposition. But no finding from such a rule is not
evidence that the pattern is absent. The page counts these rules, so they are never hidden.

Each finding has an id that starts with `f-`. It is computed from the finding's content, so
the same analysis always gives the same ids, also in `logicproof verify`.

## Record a disposition

For each finding choose one of:

| Disposition | When | Justification |
|---|---|---|
| **Change confirmed** | The finding is correct and the change is intended; review and re-tests cover it. Not offered when the vendor compare lists a change that LogicProof does not see. | Optional for a verdict; required for a vendor compare difference. |
| **Not relevant** | The finding needs no action. | Required: at least one full sentence (at least 15 characters and three words). |
| **Product defect** | LogicProof is wrong here, for example it missed a change the vendor compare lists. The audit log gets a separate product-defect entry. | Required. |

On a **rule finding** the choices read differently, and every choice needs a justification:

| Disposition on a rule finding | When | Justification |
|---|---|---|
| **Accepted deviation** | The rule flags correctly and the pattern is intended here. | Required: at least one full sentence. Say why the deviation is acceptable and what covers it. |
| **Not relevant** | The flag is correct but needs no action here. | Required: at least one full sentence. |
| **Product defect** | The rule flagged wrongly: LogicProof is wrong here. | Required. |

In the signed approval, *Accepted deviation* is stored as `confirmed` on a finding whose
source is `rule`. The label is the same decision, named for what it means on a rule.

"At least one full sentence" is LogicProof's reading of a sentence: at least 15 characters
(the policy minimum) and at least three words. It is not a rule from a standard.

**How the choices map to the review steps of the product description (J3):** "Agree" is
*Change confirmed* (*Accepted deviation* on a rule finding). "Not relevant (reason)" is *Not
relevant*. "Needs analysis" is not a disposition: send the analysis back with **Send back for
more analysis** in the review panel. The findings section shows this mapping under **How
these choices map to the review steps**.

Then select **Record disposition**. The card shows who recorded it, in which role, when, and
the audit entry number.

- **Who:** the author of the analysis, or a safety reviewer or approver of the project.
  Administrators cannot record dispositions.
- **Candidate explanations:** for vendor compare differences LogicProof offers possible
  explanations. **Copy into the justification** copies one into the text field. Nothing is
  recorded until you select **Record disposition**; you can edit the text first.
- **Keyboard:** Tab moves into the group of dispositions, the arrow keys choose one, Tab moves
  on to the justification and the button. Errors appear as text next to the field, and the
  field is marked invalid.

## Send to review and approve

The review panel and the findings section show **N of M findings dispositioned**. While a
blocking finding has no disposition:

- the author cannot send the analysis to review, and
- the approver cannot approve it.

If someone tries anyway (for example from a page loaded earlier), the server refuses and the
error lists the open findings as links.

**Four-eyes per disposition.** By default, a person who recorded, or last changed, the
disposition of a blocking finding cannot approve that analysis. A different approver must
approve it (*Four-eyes rule: you recorded or last changed the disposition of a blocking
finding*). "Recorded" means recorded first: if someone else later changes your disposition,
you still count. The review panel states the policy. An administrator can allow it for a
site with a single approver (server setting `approver_may_disposition`). The signed approval
then names the policy `lp.four-eyes.approver-dispositions`, so the record shows which rule
applied.

The approval statement (`logicproof.approval/3`) binds every disposition: finding id, kind,
justification, who, role and time. When you approve, the page sends the list you saw. If
someone changed a disposition in the meantime, the server refuses (*The dispositions changed
after you loaded the page*); reload the page and check them again.

## Change a disposition after approval

You can still change a disposition on an approved analysis. The page warns you first. When you
do:

- the approval is withdrawn and the analysis returns to **In review**;
- the audit log gets an *invalidation* entry that states the finding, the old and the new
  disposition, and the withdrawn approval;
- the page lists the approval under **Withdrawn approvals**, and the history shows
  *Approval withdrawn*;
- the signed record and approval statement are no longer offered for download until someone
  approves again (with the four-eyes rule).

**When the server's safety rule set changes.** A new LogicProof version can bring another rule
set. At its first start, the server withdraws the approval of every approved analysis that
was checked with another rule set (or with none). The audit entry says *rule-set*, and
**Withdrawn approvals** explains it. Such an analysis cannot be approved again (*This
analysis ran another safety rule set …*): start a new analysis of the change, so that the
current rules check it.

## Product defects for the vendor

A *Product defect* disposition writes a product-defect entry to the audit log. Nothing is
sent anywhere: LogicProof has no telemetry. To report defects to the vendor, an
administrator opens **Users** and selects **Download product-defect entries** under **Audit
log export**. People with the Auditor role can use the same server address,
`/api/v1/audit/export?action=product-defect`. The file has one verified audit entry per line
(JSON Lines), and the download itself is an audit entry. The file contains block names,
pseudonymous ids and justifications: read it before you send it, and send it the way your
company sends files to suppliers.

## Comments and mentions

Each finding has a comment thread.

- Comments are plain text, up to 2000 characters. Line breaks are kept. Nothing is formatted:
  text such as `<b>` is shown as typed.
- Every comment is an entry in the hash-chained audit log and stays in the analysis history.
  Comments cannot be edited or deleted.
- Write `@username` to mention a project member. They get a notification in LogicProof (the
  **Notifications** button at the top shows the number of unread ones). No e-mail is sent.
  Names that are not project members stay plain text.
- Viewers, auditors and release managers can read comments but not write them.

## Verify offline

`logicproof verify --approval <approval file> … <record file>` checks an `approval/3`
statement like older ones and, when it can re-run the analysis (with `--old`, `--new`,
`--register` and the other inputs), also checks that every finding of the re-run has the
disposition the approval binds (`approval.dispositions-complete`). This includes rule findings,
because the re-run runs the rule checks when the record has binding schema 3, and a rule
disposition without a justification fails `approval.dispositions`. Approvals made before this
change (`approval/1`, `approval/2`) still verify; the disposition check is skipped for them.

## Analyzer sandbox

The analysis page also shows the operating-system sandbox the analysis process reported
(**Analyzer sandbox**). This report is **self-attested by the analyzer**: the process that read
the project files writes it, so a compromised analyzer could report anything. The page also
says whether it matches the server's own sandbox check at start-up. A difference is worth a
question to the administrator.
