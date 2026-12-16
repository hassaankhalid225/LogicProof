# Findings, dispositions and comments

This page explains how to record a decision for each finding of a change analysis, how to
discuss a finding with colleagues, and what the approval binds. LogicProof flags findings and
suggests explanations; the decision and its justification are yours. LogicProof is decision
support, not a certifier.

Background: ADR-0034 (`docs/decisions/ADR-0034-finding-dispositions.md`).

## What a finding is

The analysis page lists the findings under **Findings and dispositions**. There are two kinds
today:

- **Vendor compare difference.** The analysis used a typed vendor-compare list, and LogicProof
  and the list differ (R1 to R4 in the reconciliation section). Every difference is blocking.
- **Safety-function verdict.** A safety function is *Affected* or *Unknown*. Functions that are
  *Not affected* are not findings.

Each finding has an id that starts with `f-`. It is computed from the finding's content, so
the same analysis always gives the same ids, also in `logicproof verify`.

## Record a disposition

For each finding choose one of:

| Disposition | When | Justification |
|---|---|---|
| **Change confirmed** | The finding is correct and the change is intended; review and re-tests cover it. Not offered when the vendor compare lists a change that LogicProof does not see. | Optional for a verdict; required for a vendor compare difference. |
| **Not relevant** | The finding needs no action. | Required: at least one full sentence (at least 15 characters and three words). |
| **Product defect** | LogicProof is wrong here, for example it missed a change the vendor compare lists. The audit log gets a separate product-defect entry. | Required. |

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
disposition the approval binds (`approval.dispositions-complete`). Approvals made before this
change (`approval/1`, `approval/2`) still verify; the disposition check is skipped for them.

## Analyzer sandbox

The analysis page also shows the operating-system sandbox the analysis process reported
(**Analyzer sandbox**). This report is **self-attested by the analyzer**: the process that read
the project files writes it, so a compromised analyzer could report anything. The page also
says whether it matches the server's own sandbox check at start-up. A difference is worth a
question to the administrator.
