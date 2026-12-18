# LogicProof web app — English (ADR-0017). Keys must exist in every locale (NFR-070).
# Wording rules: POLICIES_DRAFT §6 (flags, suggests, evidence; never certifies or guarantees).

## Shell

app-name = LogicProof
app-tagline = Safety change-impact analysis for PLC code
nav-language = Language
nav-theme = Theme
theme-light = Light
theme-dark = Dark
skip-to-content = Skip to main content
signed-in-as = Signed in as
admin = Admin
logout = Sign out
loading = Loading…
not-found-heading = Page not found
back-to-projects = Back to projects
nav-main = Main
nav-dashboard = Dashboard
nav-projects = Projects
nav-users = Users
nav-account = Account
home-disclaimer = Decision support only. LogicProof does not perform the acceptance of changes; a qualified person reviews and approves every result.
session-warning = Your session ends in about { $minutes } minutes because there was no activity. Text you typed but did not send is lost when it ends.
session-stay = Stay signed in

## Verdicts, statuses, roles

verdict-affected = Affected
verdict-not-affected = Not affected
verdict-unknown = Unknown
count-unknown = { $n } unknown
count-affected = { $n } affected
count-not-affected = { $n } not affected
status-draft = Draft
status-in-review = In review
status-approved = Approved
status-rejected = Rejected
status-needs-analysis = Needs analysis
role-viewer = Viewer
role-author = Author
role-safety-reviewer = Safety reviewer
role-safety-approver = Safety approver
role-release-manager = Release manager
role-auditor = Auditor
roles-none = no role
optional = (optional)
required = (required)

## Login

login-heading = Sign in
login-intro = Sign in with the account your administrator created for you on this server.
login-username = Username
login-password = Password
login-busy = Signing in…
login-submit = Sign in

## Projects

projects-heading = Projects
projects-empty = You are not a member of any project yet. Ask an administrator to add you.
projects-empty-admin = There are no projects yet. Create the first one below.
projects-caption = Projects you are a member of
col-project = Project
col-my-roles = My roles
col-analyses = Analyses
col-in-review = In review
project-create-heading = Create a project
project-create-name = Project name
project-create-folder = Input folder (optional)
project-create-folder-help = A folder under the input share, for example line-3. Analyses of this project can then read only beneath it. Empty: the whole input share.
project-create-submit = Create project
project-roles-note = Administrators create projects and assign roles; they cannot author, review or approve analyses.
project-heading-fallback = Project
breadcrumb-label = Breadcrumb
project-my-roles = Your roles in this project: { $roles }
analyses-heading = Change analyses
analyses-empty = No change analyses yet.
col-analysis = Analysis
col-status = Status
col-verdicts = Verdicts
col-author = Author
col-created = Created

## Dashboard

dashboard-heading = Dashboard
dashboard-intro = What needs your action comes first: reviews waiting for your decision, your open analyses and mentions. Below are the latest flagged safety functions and your projects.
dashboard-empty = You are not a member of any project yet. Ask an administrator to add you.
dashboard-empty-admin = There are no projects yet. Create one on the projects page.
dashboard-admin-note = As an administrator you see the number of analyses only. Analysis content is visible to project members.
dashboard-counts = Analyses by status
dashboard-waiting = Waiting for your decision
dashboard-waiting-none = No review is waiting for your decision.
dashboard-flags = Recently flagged safety functions
dashboard-flags-intro = Affected and unknown verdicts from the newest analyses.
dashboard-flags-none = No affected or unknown verdicts.
col-function = Safety function
col-verdict = Verdict

## Members and accounts (administrators)

members-heading = Members
members-none = This project has no members yet.
col-member = Person
col-username = Username
col-roles = Roles
members-edit-heading = Set roles
members-edit-intro = Choose a person and the roles they hold in this project. Clearing all roles removes the person from the project. Every change is written to the audit log.
members-person = Person
members-choose = Choose a person
members-roles = Roles
members-save = Save roles
members-saved = Roles of { $name } saved.
members-no-users = There are no accounts that can be added. Create accounts on the users page first.
users-heading = Users
users-intro = Local accounts on this server. Administrators create accounts and assign project roles; they cannot author, review or approve analyses.
users-caption = Accounts
col-display-name = Display name
col-admin = Administrator
yes = Yes
no = No
user-create-heading = Add a user
user-create-username = Username
user-create-username-help = Letters, digits, dot, underscore and hyphen; at most 64 characters.
user-create-display-name = Display name
user-create-password = Initial password
user-create-password-help = At least 12 characters and not the username. Give it to the person through a secure channel; it is not shown again.
user-create-password-confirm = Repeat the password
user-create-admin = Administrator account (manages projects, accounts and roles; cannot review)
user-create-submit = Add user
user-create-busy = Adding…
user-created = Account { $username } added. The password is not shown again.
col-account-status = Status
col-account-actions = Actions
user-status-active = Active
user-status-disabled = Disabled
user-password-by-other = password set by an administrator
user-is-you = Your account
user-disable = Disable
user-enable = Enable
user-disable-for = Disable: { $username }
user-enable-for = Enable: { $username }
user-grant-admin = Make administrator
user-revoke-admin = Remove administrator
user-grant-admin-for = Make administrator: { $username }
user-revoke-admin-for = Remove administrator: { $username }
user-updated = Account { $username } changed. Its open sessions were ended. The change is in the audit log.
user-reset-heading = Reset a password
user-reset-intro = Sets a new password for another account and ends its sessions. Give the password to the person through a secure channel and ask them to change it. While you know both passwords, an analysis by one account cannot be approved by the other (four-eyes rule).
user-reset-person = Account
user-reset-choose = Choose an account
user-reset-password = New password
user-reset-confirm = Repeat the new password
user-reset-submit = Set new password
user-reset-done = New password set for { $username }. The person should change it on the Password page.
users-two-admin-on = The two-admin rule is on: making an account an administrator takes a request by one administrator and a confirmation by a second, independent administrator.
users-two-admin-off = The two-admin rule is off: one administrator can make another account an administrator. The operator guide recommends the rule for sites with two or more administrators.
user-you = you
user-admin-pending = No; requested by { $name }, waiting for a second administrator
user-admin-requested = Administrator rights for { $username } requested. A second, independent administrator must confirm. The request is in the audit log.
user-admin-confirmed = Administrator rights for { $username } confirmed. The change is in the audit log.
user-admin-requested-by-you = You asked; another administrator must confirm.
user-created-admin-requested = Administrator rights are requested; a second administrator must confirm them on this page.
user-confirm-admin = Confirm administrator
user-confirm-admin-for = Confirm administrator: { $username }
user-pending-heading = Waiting for a second administrator ({ $n })
user-pending-intro = Under the two-admin rule a second administrator confirms each request. The server refuses a confirmation by an administrator who controls the requester's account or is controlled by it (one created the other or set the other's password).
user-pending-item = { $name } ({ $username }): administrator rights requested by { $by }
account-heading = Your account
account-password-heading = Change your password
account-password-intro = Enter your current password and a new one. Your other sessions end; this one stays signed in. The change is in the audit log.
account-password-current = Current password
account-password-new = New password
account-password-help = At least 12 characters and not your username.
account-password-submit = Change password
account-password-busy = Changing…
account-password-changed = Your password was changed.
account-password-by-other = Your password was set by an administrator. Change it now so that only you know it.

## New analysis

new-analysis-heading = New change analysis
new-analysis-intro = Compare two exported project folders on this server. Paths are relative to { $root }.
new-analysis-title = Title
new-analysis-old-path = Old version folder
new-analysis-new-path = New version folder
new-analysis-register-path = Safety-function register (JSON)
new-analysis-hints-path = Model hints (JSON)
new-analysis-paths-help = Use forward slashes, for example press/old. Paths outside { $root } and symbolic links are refused.
new-analysis-vendor-heading = Vendor compare list (optional)
new-analysis-vendor-intro = If you transcribed the vendor compare result into a logicproof.vendor-compare/1 file, LogicProof reconciles it with its own findings. The file, its content hash and you, as the signed-in person who typed it, are bound into the signed change record.
new-analysis-vendor-compare-path = Vendor compare list (JSON)
new-analysis-busy = Analysing…
job-state-queued = The analysis is queued and starts when an analysis slot is free.
job-state-running = The analysis is running. This page opens the result when it is ready.
new-analysis-submit = Run analysis

## Analysis page

analysis-title-suffix = Change analysis
steps-label = Review progress
step-draft = Draft
step-in-review = In review
step-decision = Decision
meta-author = Author
meta-created = Created
meta-old = Old version
meta-new = New version
meta-files = { $n ->
    [one] { $n } file
   *[other] { $n } files
}
meta-register = Register
meta-hints = hints
meta-mode = Analysis mode
meta-vendor-compare = Vendor compare list
meta-typed-by = typed by { $name }
meta-impact-hash = Impact hash
meta-record-hash = Record hash
banner-blocking = Some input files could not be read completely
banner-blocking-body = Verdicts that depend on unreadable content are shown as Unknown. Check the intake report before relying on this analysis.
banner-incomplete = { $n ->
    [one] { $n } call could not be resolved
   *[other] { $n } calls could not be resolved
}
version-name = { $version ->
    [old] old version
    [new] new version
   *[other] { $version }
}
sf-heading = Safety functions
sf-summary = { $affected } affected, { $unknown } unknown, { $notAffected } not affected; { $changes ->
    [one] { $changes } change
   *[other] { $changes } changes
} in total.
sf-none = The register lists no approved safety functions.
sf-not-analysed = Not analysed (register status is not approved):
sf-engine-reason = Analysis note:
sf-changes = { $n ->
    [one] { $n } change on the path
   *[other] { $n } changes on the path
}
sf-inputs-changed = Inputs changed: { $added } added, { $removed } removed
sf-input-added = Added:
sf-input-removed = Removed:
sf-incomplete-title = Incomplete evidence
sf-incomplete-version = In the { $version } version:
sf-incomplete-top = The safety function's own outputs are affected.
# A contributor for a variable array index lists the array elements it reaches (ADR-0061).
sf-incomplete-elements = { $n ->
    [one] { $n } element reached
   *[other] { $n } elements reached
}
evidence-path-label = Evidence path for { $sf }
evidence-path-unit-label = Evidence path for { $unit }
path-version = Path in the { $version } version
rule-label = Rule { $rule }
rule-V1 = The register mapping of this safety function changed.
rule-V2 = A change reaches an output of this safety function.
rule-V3 = Part of the code could not be analysed, so no verdict is possible.
rule-V4 = The content needed for a verdict is not visible.
rule-V5 = No change reaches an output of this safety function.
qualifier-restart-only = Start value or startup code
qualifier-timing = Timing
qualifier-context-merged = Contexts merged
qualifier-coarse = Coarse
edge-D = same scan
edge-DO = same or next scan (order not known)
edge-C = same scan (controls)
edge-P = via call
edge-NS = next scan
edge-X = other task
edge-E = external write (HMI/communication)
edge-IO = input/output
edge-R = on restart
category-logic = Logic
category-parameter = Parameter
category-timer-preset = Timer preset
category-wiring = Wiring
category-io-address = I/O address
category-interface = Interface
category-call-target = Call target
category-control-flow = Control flow
category-order = Order
category-attribute = Attribute
category-hmi-access = HMI access
category-added = Added
category-removed = Removed
category-renamed = Renamed
category-moved = Moved
change-old = Old
change-new = New
change-source = Source:
ua-heading = Unchanged but affected
ua-intro = Blocks that did not change themselves but lie on a path from a change to a safety function.
ua-functions = affects { $list }
f-unit = F block
none-found = None found.
nc-heading = Changed but not called
nc-intro = Changed blocks that no task calls; they do not affect any verdict in this version.
nc-in = not called in the { $version } version ({ $units })
rno-heading = Changes that reach no safety output
rno-intro = These changes were traced but do not reach an output of an analysed safety function.
rt-heading = Suggested re-tests
rt-intro = Revalidation scope suggested from the validation plan in the register. A qualified person decides the final scope.
rt-suggested = { $n ->
    [one] { $n } suggested test
   *[other] { $n } suggested tests
}
rt-not-suggested = { $n ->
    [one] { $n } test not suggested
   *[other] { $n } tests not suggested
}
rt-none-suggested = No re-test is suggested.
rt-items = Further items to check
rt-flags = Flags
col-test = Test
col-functions = Safety functions
col-why = Why suggested
col-why-not = Why not suggested
ch-heading = All changes ({ $n })
ch-none = The two versions have no semantic differences.
download-result = Download the analysis result (JSON)

## Reconciliation with the vendor compare (WEB-09)

recon-heading = Reconciliation with the vendor compare
recon-none = No vendor compare list was given for this analysis, so LogicProof's changes were not compared with the vendor compare. The vendor compare stays the authority; check it as usual.
recon-intro = A person typed the blocks that the vendor compare shows as changed into a list. LogicProof compares this list with the blocks it sees as changed and flags every difference for a person to resolve. The vendor compare stays the authority. The reconciliation does not change any verdict on this page.
recon-typed-by = Typed by
recon-typed-by-author = { $name } (the signed-in author; recorded by the server)
recon-typed-by-stated = { $name } (stated, not authenticated)
recon-filter = Compare filter
recon-filter-f-blocks = F-blocks only
recon-filter-f-cert = F-blocks only, narrower vendor filter (which blocks it covers is not verified)
recon-filter-standard-blocks = Standard blocks only
recon-filter-all = No filter (every block compared)
recon-listed = Blocks in the list
recon-listed-n = { $n ->
    [one] { $n } block
   *[other] { $n } blocks
}
recon-source = Source, as typed
recon-signatures = Collective F-signature, old and new (as typed)
recon-to = changed to
recon-differences = { $n ->
    [one] LogicProof flags { $n } difference between its changes and the list
   *[other] LogicProof flags { $n } differences between its changes and the list
}
recon-differences-body = Each difference is blocking: resolve it with the engineer and record a disposition for each one under Findings and dispositions before the analysis is sent to review or approved.
recon-no-differences = No difference between LogicProof's changes and the typed list within the compare filter.
recon-count = { $status }: { $n }
recon-group-n = ({ $n ->
    [one] { $n } entry
   *[other] { $n } entries
})
recon-status-only-vendor = Only in the vendor list
recon-status-only-logicproof = Only in LogicProof
recon-status-no-match = No one-to-one match
recon-status-signature = Collective F-signature differs
recon-status-matched = Matched
recon-status-out-of-scope = Out of scope
recon-meaning-only-vendor = The vendor compare shows a change that LogicProof does not see within the compare filter. Possible causes: the export is incomplete, the block is generated by the system, or LogicProof missed a change. Check the block in the vendor compare before you decide; if LogicProof missed a change, report it as a product defect.
recon-meaning-only-logicproof = LogicProof sees a change that the typed list does not show. Check whether a block was left out when the list was typed, and whether the vendor compare used the filter { $filter }.
recon-meaning-no-match = The typed name or block number does not identify exactly one block, so LogicProof cannot pair it. Check the name and the number in the list.
recon-meaning-signature = The typed collective F-signatures do not fit the F-block changes LogicProof sees. Check the signatures against the printouts of both versions.
recon-meaning-matched = The list names the block and LogicProof sees a change in it. Nothing to resolve here; the effect on safety functions is in the verdicts above.
recon-meaning-out-of-scope = LogicProof sees a change in these blocks, but as LogicProof classifies them they are outside the compare filter ({ $filter }), so the list neither confirms nor contradicts them. Their effect on safety functions is in the verdicts above. This group is worked out on this page from the change list; it is not part of the signed reconciliation result.
recon-number = block number { $n }
recon-vendor-note = Note in the list:
recon-seen = LogicProof sees:
recon-seen-categories = Changes LogicProof sees:
recon-candidates = { $n ->
    [one] { $n } possible explanation (offered, never applied)
   *[other] { $n } possible explanations (offered, never applied)
}
recon-invisible-named = Content not visible and named in the list (unchanged status not established)
recon-established = Content not visible, within the filter and not named (unchanged status taken from the list, rule V4)
recon-notes = Notes from the reconciliation
recon-binding-heading = How the change record binds this list
recon-binding-intro = The change record binds this list (record-binding/2): the SHA-256 of the file, the hash of its content and the person who typed it. logicproof verify --vendor-compare recomputes both hashes and re-runs the analysis with the list. If the list file changes after the analysis, the server refuses the approval.
recon-binding-file = List file
recon-binding-sha256 = File SHA-256
recon-binding-sha256-older = not shown for analyses created before this server version (see the audit log entry of the import)
recon-binding-content-hash = Content hash
recon-binding-typed-by = Typed by (pseudonymous id)
recon-binding-recon-hash = Reconciliation hash
recon-banner = { $n ->
    [one] LogicProof and the typed vendor compare list differ in { $n } place
   *[other] LogicProof and the typed vendor compare list differ in { $n } places
}
recon-banner-body = Every difference is blocking. Read the reconciliation before you decide.
recon-banner-show = Show the reconciliation

## Review

review-aside-label = Review and evidence
review-heading = Review
review-policy = Policy { $policy }: approval by a { $role } who did not author the analysis; a reason of at least { $min } characters is required.
review-errors-title = The action was not carried out
review-submit-intro = Send the analysis to review. It can no longer be changed afterwards.
review-waiting-submit = The author has not sent this analysis to review yet.
review-cannot-approve = You cannot approve this analysis
review-final-in-review = Waiting for a decision by a reviewer.
review-final-approved = Approved. The signed change record is available below.
review-final-rejected = Rejected. A rejected analysis cannot be reopened; create a new analysis instead.
review-final-needs-analysis = Sent back to the author for further analysis.
action-submit = Send to review
action-approve = Approve impact analysis
action-reject = Reject
action-needs-analysis = Send back for more analysis
done-submit = Sent to review.
done-approve = Approved. The signed change record was created.
done-reject = Rejected.
done-needs-analysis = Sent back to the author.
approve-heading = Approve { $id }
approve-what = You approve the impact analysis with record hash { $hash }. The server signs a change record with its key and adds an entry to the audit log.
approve-reason = Reason
approve-reason-help = At least { $min } characters.
approve-statement = I have reviewed the verdicts, evidence paths and suggested re-tests, and I approve this impact analysis as the basis for the revalidation scope. LogicProof is decision support; the decision is mine.
approve-password = Your password
approve-password-help = Enter your password again to confirm that you are making this decision.
sendback-heading = Send back or reject
sendback-reason = Reason
approval-heading = Signed change record
approval-by = Approved by
approval-at = Approved at
approval-reason = Reason
approval-policy = Policy
approval-file-hash = File SHA-256
approval-key = Signing key
approval-download-record = Download change record
approval-download-approval = Download approval statement
approval-download-key = Download public key
approval-file-note = The approval statement is signed separately by the server. It names the authenticated approver and refers to the change record by its file hash and record hash. The server refuses an approval where one administrator, directly or through administrator accounts they set up, controls both accounts. Without the two-admin rule one administrator can still create accounts that look independent; check the account history above.
approval-author-account = Author's account
approval-approver-account = Approver's account
account-history = created by { $created }; password set by { $password }; roles granted by { $roles }
account-unknown = not recorded
account-local-operator = the host operator (offline)
account-controlled-by = administrators in control: { $list }
account-controlled-none = administrators in control: none recorded
verify-heading = Verify the record offline
verify-intro = Run the command on a computer with the same input folders. It recomputes the analysis and checks the signatures of the record and the approval statement; it uses no network.
history-heading = History
history-created = Created
history-submit = Sent to review
history-approve = Approved
history-reject = Rejected
history-needs-analysis = Sent back for more analysis
history-audit = audit entry { $seq }

## Errors (one message per API error code)

error-generic = The request failed (code { $code }).
error-network-unreachable = The server cannot be reached. Check the connection and try again.
error-server-internal = The server could not complete the request. The details are in the server log.
error-store-unavailable = The server cannot reach its database right now. Try again in a minute; if this continues, contact the administrator.
error-analysis-internal = The analysis could not be completed. The details are in the server log.
error-api-not-found = This function is not available on the server.
error-auth-required = Please sign in.
error-auth-expired = Your session has expired. Please sign in again.
error-auth-invalid = Username or password is not correct.
error-auth-locked = Too many failed attempts. Wait a few minutes and try again.
error-csrf-invalid = The request was refused because the page is out of date. Reload the page and try again.
error-login-missing = Enter your username and password.
error-input-missing = Fill in all required fields.
error-fields-missing = Fill in the required fields: { $fields }.
error-input-name = Enter a project name (1 to 120 characters, no control characters).
error-input-title = Enter a title (1 to 200 characters, no control characters).
error-input-folder = A project folder could not be read as a TIA Portal export.
error-input-register-invalid = The safety-function register could not be read. Check that it is valid register JSON.
error-input-hints-invalid = The model hints file could not be read.
error-inputs-changed = The input files or the analysis settings of the server changed after the analysis was run. Create a new analysis from the current files.
error-path-invalid = The path is not valid. Use a relative path with forward slashes, without "..".
error-path-kind = The path points to the wrong kind of item (a folder where a file is expected or the other way round).
error-path-not-found = Nothing exists at this path.
error-path-outside-root = The path leads outside the allowed input folder.
error-path-symlink = The path contains a symbolic link. Symbolic links are refused.
error-project-not-found = The project does not exist or you are not a member.
error-analysis-not-found = The analysis does not exist.
error-record-not-found = No signed record exists for this analysis yet.
error-user-not-found = The user does not exist.
error-rbac-role = Your roles in this project do not allow this action.
error-rbac-admin = Administrators cannot author, review or approve analyses.
error-rbac-admin-only = Only an administrator can do this.
error-workflow-status = This action is not possible in the current status.
error-workflow-not-author = Only the author can send this analysis to review.
error-four-eyes-author = Four-eyes rule: you authored this analysis, so a different person must approve it.
error-four-eyes-reviewer = Four-eyes rule: you sent this analysis back earlier, so a different person must approve it.
error-reason-missing = Enter a reason.
error-reason-too-short = The reason is too short.
error-reason-invalid = The reason contains characters that are not allowed or is too long.
error-reauth-failed = The password is not correct.
error-reauth-missing = Enter your password.
error-statement-unconfirmed = Confirm the approval statement.
error-approval-not-found = No signed approval statement exists for this analysis.
error-input-username = Enter a username: 1 to 64 letters, digits, dots, underscores or hyphens.
error-input-display-name = Enter a display name (1 to 120 characters, no control characters).
error-input-password = The password does not meet the rules: at least 12 characters, no control characters, not the username.
error-input-password-mismatch = The two passwords are not the same.
error-user-exists = An account with this username already exists.
error-user-self = You cannot change your own account here. Ask another administrator.
error-four-eyes-same-admin = Four-eyes rule: one administrator set up both your account and the author's account (password, or under the two-admin rule also creation or roles), directly or through an administrator account they set up. Change your own password first, or ask an approver whose account another person set up.
error-user-admin-confirm-same = Two-admin rule: the administrator who asked for this grant controls your account, or you control theirs (one created the other or set the other's password). Ask an administrator who is independent of both to confirm.
error-server-busy = The server is busy checking passwords. Try again in a moment.
error-input-vendor-compare-invalid = The vendor compare list could not be read. Check that it is a valid logicproof.vendor-compare/1 file.
error-input-vendor-compare-typed-by = The server records you, the signed-in author, as the person who typed the vendor compare list. Another name cannot be given.
error-input-too-large = An input folder is larger than the analysis limits (number of files or total size).
error-analysis-timeout = The analysis took longer than the time limit set by the administrator and was stopped.
error-analysis-memory = The analysis used more memory than the limit set by the administrator and was stopped.
error-analysis-crashed = The analysis process ended abnormally. No result was stored. The details are in the server log.
error-analysis-output-too-large = The analysis result is larger than the limit set by the administrator. No result was stored.
error-analysis-output-invalid = The analysis result was refused because it did not pass the server's checks. No result was stored.
error-analysis-too-large = The project is too large for the analysis graph size limit (server setting analysis.max_counted_nodes). Nothing was analysed and no result was stored. Analyse a smaller folder, or ask an administrator whether this server has the memory to raise the limit in the analysis section of the server configuration.
error-job-limit = Too many of your analyses are waiting or running. Start this one when one of them has finished.
error-job-not-found = The analysis job does not exist. Jobs are not kept when the server restarts.
error-job-invalid = The analysis job could not be read by the analysis process.
error-job-version = The analysis process is a different LogicProof version than the server. Ask the administrator to install matching versions.
error-sandbox-unavailable = The analysis was not started: the required operating-system sandbox for the analysis process is not available on this server. Please contact the administrator.

## Professional UI and user control (ADR-0049)
nav-menu = Menu
nav-settings = Settings
nav-help = Help
account-intro = Your password and how your account was set up. Display preferences are in Settings.
not-found-body = The address does not lead to a page of LogicProof. Check the link or go to a starting point.
not-found-dashboard = Go to the dashboard
undo = Undo
retry = Try again
load-failed = The page could not be loaded.
toast-region = Messages
toast-dismiss = Dismiss: { $text }
confirm-cancel = Cancel
toc-label = On this page
action-print = Print
analysis-go-review = Go to review
verdict-help-summary = What do the verdicts mean?
verdict-help-more = All terms in the help
help-verdict-unknown = LogicProof cannot decide, for example because code is missing, protected or could not be analysed. A person must check this safety function. Unknown is never treated as not affected.
help-verdict-affected = At least one change reaches an output of this safety function along an evidence path. The re-tests it suggests are a starting point; a person decides the scope.
help-verdict-not-affected = No change reaches an output of this safety function in the analysed code. This holds only for the inputs LogicProof received.

## Tables
table-count = { $n ->
    [one] 1 row
   *[other] { $n } rows
}
table-showing = Rows { $from } to { $to } of { $n } (of { $total } in total)
table-no-match = No row matches “{ $q }”.
table-clear-filter = Clear the filter
table-pages = Pages of { $caption }
table-page = Page { $page } of { $pages }
table-previous = Previous page
table-next = Next page

## Dashboard work queue
queue-heading = Needs your action
queue-reviews = { $n ->
    [one] 1 review waiting for your decision
   *[other] { $n } reviews waiting for your decision
}
queue-mine = { $n ->
    [one] 1 of your analyses is open
   *[other] { $n } of your analyses are open
}
queue-mentions = { $n ->
    [one] 1 unread mention
   *[other] { $n } unread mentions
}
queue-mine-heading = Your open analyses
queue-mine-intro = Analyses you authored that are a draft or were sent back to you.
queue-mine-none = None of your analyses is open.
queue-mentions-heading = Unread mentions
queue-mentions-none = No unread mention.
dashboard-projects-heading = Your projects

## Projects, project and releases
projects-intro = The projects you are a member of. Open a project to start an analysis or to see its releases.
projects-filter = Filter projects
project-created = Project { $name } ({ $id }) was created.
analyses-filter = Filter analyses
members-filter = Filter members
new-analysis-jump = New analysis
releases-go-create = New release
releases-filter = Filter releases
releases-serials-filter = Filter serial numbers
users-filter = Filter accounts
users-none = There are no accounts yet.

## Findings, drafts and counters
findings-show-legend = Show findings
findings-show-all = All ({ $n })
findings-show-open = Without disposition ({ $n })
findings-open-none = Every blocking finding has a disposition.
draft-restored = Restored the text you had not sent yet (kept on this device only).
draft-discard = Discard the restored text
draft-discarded = Restored text discarded.
counter-sentence = { $chars } characters, { $words } words: needs at least { $min } characters and { $minWords } words.
counter-sentence-ok = { $chars } characters, { $words } words: long enough.
counter-chars = { $chars } characters: needs at least { $min }.
counter-chars-ok = { $chars } characters: long enough.
sendback-reason-help = At least { $min } characters. The author sees this reason.

## Confirmations
confirm-approve-title = Approve { $id }?
confirm-approve-body = The server signs the change record with record hash { $hash } in your name and adds your approval with your reason to the audit log.
confirm-approve-after = An approval is not edited afterwards. If a disposition changes later, the approval is withdrawn and the analysis returns to review.
confirm-approve-ok = Approve and sign
confirm-reject-title = Reject { $id }?
confirm-reject-body = A rejected analysis cannot be reopened; the author must create a new analysis. Your reason is shown to the author and recorded in the audit log.
confirm-reject-ok = Reject the analysis
confirm-needs-analysis-title = Send { $id } back to the author?
confirm-needs-analysis-body = The author can change the dispositions and send the analysis to review again. Your reason is shown to the author and recorded in the audit log.
confirm-needs-analysis-ok = Send back
confirm-disp-title = Change the disposition of { $subject }?
confirm-disp-body = { $id } is approved. Changing a disposition withdraws the approval and returns the analysis to review; the audit log records what changed.
confirm-disp-ok = Change and withdraw the approval
confirm-release-title = Create release { $label }?
confirm-release-body = { $n ->
    [one] The server builds the evidence pack from 1 approved change ({ $ids }) and records the release in the audit log.
   *[other] The server builds the evidence pack from { $n } approved changes ({ $ids }) and records the release in the audit log.
}
confirm-release-permanent = A release cannot be deleted or edited afterwards. A later change needs a new release.
confirm-release-ok = Create the release
confirm-user-sessions = The change is recorded in the audit log and ends the account's sessions.
confirm-user-disable-title = Disable the account { $username }?
confirm-user-disable-body = The person can no longer sign in until an administrator enables the account again.
confirm-user-disable-ok = Disable the account
confirm-user-revoke-title = Remove administrator rights from { $username }?
confirm-user-revoke-body = The person can no longer manage accounts, projects or roles.
confirm-user-revoke-ok = Remove administrator rights
confirm-user-grant-title = Make { $username } an administrator?
confirm-user-grant-body = Administrators manage accounts, projects and roles. Under the two-admin rule a second administrator must confirm.
confirm-user-grant-ok = Make administrator
confirm-user-unlink-title = Remove the single sign-on link of { $username }?
confirm-user-unlink-body = The person can no longer sign in through single sign-on until the account is linked again.
confirm-user-unlink-ok = Remove the link

## Keyboard shortcuts
kbd-open = Keyboard shortcuts
kbd-heading = Keyboard shortcuts
kbd-intro = Single keys work when the cursor is not in a text field. Press the keys one after the other, not together.
kbd-off-note = Single-key shortcuts are turned off. Turn them on below or in Settings.
kbd-never = Shortcuts never send, approve or delete anything; they only move focus and open pages.
kbd-close = Close
kbd-or = or
kbd-col-keys = Keys
kbd-col-action = Action
kbd-scope-global = Everywhere
kbd-scope-analysis = On an analysis
kbd-scope-trace = On a traceability graph
kbd-help = Show this list of shortcuts
kbd-search = Go to the filter field of the page
kbd-go-dashboard = Go to the dashboard
kbd-go-projects = Go to projects
kbd-go-settings = Go to settings
kbd-go-help = Go to help
kbd-escape = Close a dialog or the menu
kbd-next-item = Next safety function or finding
kbd-previous-item = Previous safety function or finding
kbd-review = Go to the review section
kbd-trace-toggle = Switch between graph and table

## Settings (kept in this browser only)
settings-heading = Settings
settings-intro = Display preferences for you on this device. They are kept in this browser only and never sent to the server.
settings-saved-local = Changes apply at once and are kept in this browser.
settings-not-kept = This browser does not allow LogicProof to keep settings. They apply until you close the page.
settings-language-heading = Language
settings-language = Language of the interface
settings-language-auto = Same as the browser
settings-language-en = English
settings-language-de = Deutsch
settings-language-help = Reports have their own language, chosen when you download them.
settings-appearance-heading = Appearance
settings-theme = Colour scheme
settings-theme-system = Same as the operating system
settings-theme-light = Light
settings-theme-dark = Dark
settings-density = Table and list spacing
settings-density-comfortable = Comfortable
settings-density-comfortable-help = More space between rows; easier to read and to hit.
settings-density-compact = Compact
settings-density-compact-help = More rows on the screen; targets stay at least 24 pixels.
settings-motion = Motion
settings-motion-system = Same as the operating system
settings-motion-reduce = Always reduce motion
settings-work-heading = Work
settings-time = Times
settings-time-utc = UTC (as in the records)
settings-time-local = Local time of this device
settings-time-example = Example: { $example }
settings-time-help = Records and the audit log always store UTC. Point at a time to see the stored value.
settings-start = Start page after sign-in
settings-start-dashboard = Dashboard
settings-start-projects = Projects
settings-rows = Rows per table page
settings-keys-heading = Keyboard
settings-keys-help = Single-key shortcuts such as “j” or “?” can interfere with speech input. Turn them off here; Tab, Enter and Escape keep working.
settings-shortcuts-on = Single-key shortcuts on
settings-device-heading = This device
settings-device-intro = Texts you have not sent yet (justifications, reasons, comments) are kept in this browser for up to 30 days so they are not lost. They are deleted when you send them.
settings-drafts-count = { $n ->
    [0] No unsent texts are kept.
    [one] 1 unsent text is kept.
   *[other] { $n } unsent texts are kept.
}
settings-drafts-delete = Delete unsent texts
settings-drafts-deleted = { $n ->
    [one] 1 unsent text deleted.
   *[other] { $n } unsent texts deleted.
}
settings-reset = Reset settings to defaults
settings-reset-done = Settings reset to defaults.

## Help and glossary
help-heading = Help and glossary
help-intro = The terms of LogicProof in plain words. LogicProof flags and suggests; the people named in the record decide.
help-keys-intro = Every action works with the keyboard alone. Single-key shortcuts are optional and can be turned off in Settings.
help-verdicts-heading = Verdicts
help-verdicts-intro = Every safety function of the register gets one verdict per analysis, shown with a mark and a word, never by colour alone.
help-rules-heading = Rules V1 to V5
help-rules-intro = The verdict comes from fixed rules. The page of a safety function names the rule that decided.
help-qualifiers-heading = Qualifiers of an affected verdict
help-qualifier-restart-only = Only start values, retain flags or startup code changed on every path. The change takes effect when start values are loaded; when exactly depends on the vendor (UNVERIFIED).
help-qualifier-timing = Only a timer preset or time setting changed on every path.
help-qualifier-context-merged = Every path merges call contexts; the path may not exist for this instance.
help-qualifier-coarse = Every path passes an instruction whose exact pin-level behaviour LogicProof has not verified.
help-dispositions-heading = Dispositions
help-dispositions-intro = A person records a disposition for every blocking finding before the analysis can go to review.
help-status-heading = Status of an analysis
help-status-draft = The author is working on it: dispositions can be recorded and changed.
help-status-in-review = Sent to review; waiting for a decision by an approver.
help-status-needs-analysis = Sent back to the author with a reason; the author can change it and send it again.
help-status-approved = An approver signed it. The signed change record and the approval statement are on the analysis page.
help-status-rejected = Rejected with a reason; it cannot be reopened. Start a new analysis.
help-review-heading = Review and records
help-four-eyes = Four-eyes rule
help-four-eyes-text = The person who authored an analysis cannot approve it. By default, an approver who recorded or last changed the disposition of a blocking finding cannot approve it either; the analysis page shows the policy in force. The server enforces these rules, not the page.
help-evidence-path = Evidence path
help-evidence-path-text = The chain of elements from a change to an output of a safety function that led to the verdict. Every step can be checked in the code.
help-unchanged-affected = Unchanged but affected
help-reconciliation = Reconciliation with the vendor compare
help-record = Signed change record
help-record-text = The server signs the analysis result, the dispositions and the approval with its key. The record can be checked offline later.
help-hash = Record hash
help-hash-text = A fingerprint (SHA-256) of the record. The same inputs always give the same hash, so a changed record is detectable.
help-stale = Withdrawn approval
help-stale-text = An approval is withdrawn when a disposition changes after it, or when the server runs another rule set. The audit log keeps the withdrawn approval.

## UI follow-ups (ADR-0052): command palette, shortcut keys, sign-in, rendered changes, trace
palette-open = Commands
palette-heading = Go to or do
palette-search = Search pages and actions
palette-help = Type to filter. Up and down arrows choose, Enter runs, Escape closes. Nothing here sends, approves or signs anything.
palette-results = Pages and actions
palette-count = { $n ->
    [one] 1 result
   *[other] { $n } results
}
palette-none = Nothing matches “{ $q }”.
palette-group-page = On this page
palette-group-go = Go to
palette-group-prefs = Display and keyboard
palette-go-words = go open page
palette-section-words = section jump
palette-trace-words = trace traceability graph path
palette-trace-current = Traceability graph of the current safety function
palette-trace-of = Traceability graph of { $sf } { $name }
palette-go-analysis = Analysis { $aid }
palette-go-changes = Rendered changes of { $aid }
palette-go-project = Project { $pid }
palette-go-releases = Releases of { $pid }
palette-shortcuts = Show the keyboard shortcuts
palette-shortcuts-words = keys keyboard shortcut
palette-keys-off = Turn single-key shortcuts off
palette-keys-on = Turn single-key shortcuts on
palette-lang = Language: { $lang }
palette-theme-light = Colour scheme: light
palette-theme-dark = Colour scheme: dark
palette-theme-system = Colour scheme: same as the operating system
kbd-palette = Command palette: search pages and actions
kbd-go = Start a “go to” (then the second key)
kbd-next-finding = Next finding
kbd-previous-finding = Previous finding
kbd-next-function = Next safety function
kbd-previous-function = Previous safety function
kbd-evidence = Evidence path of the current safety function
kbd-comment = Comment on the current finding
kbd-choice-1 = Choose the first disposition of the current finding (you still save it)
kbd-choice-2 = Choose the second disposition of the current finding (you still save it)
kbd-choice-3 = Choose the third disposition of the current finding (you still save it)
kbd-next-change = Next change
kbd-previous-change = Previous change
kbd-diff-layout = Switch between side by side and stacked
kbd-scope-changes = On rendered changes
kbd-scope-go = After the “go to” key
kbd-layout-note = Keys are matched by the character they type, so they also work on German keyboards. Keys that need AltGr or Shift there can be changed to letters.
kbd-change-keys = Change keys in Settings
help-back-to-sign-in = Back to sign-in
login-help-heading = Trouble signing in?
login-help-password = Forgot your password? Ask an administrator of this server to set a new one. There is no reset by e-mail.
login-help-locked = After { $attempts } failed attempts the account is locked for { $minutes } minutes. Then try again.
login-help-session = A session ends after { $idle } minutes without activity and after { $hours } hours at the latest. What you typed and did not send is kept in this browser.
login-help-sso = If your site uses { $provider }, use the button above. Your administrator must have created or approved your account first.
login-help-cookie = LogicProof needs its session cookie for this site. Allow cookies for this address.
login-username-missing = Enter your username.
login-password-missing = Enter your password.
login-show-password = Show password
login-caps-lock = Caps Lock is on.
settings-diff = Rendered changes
settings-diff-auto = Side by side on wide screens, stacked on narrow ones
settings-diff-auto-help = Below about 640 pixels the old and new version are always shown one above the other.
settings-diff-side = Side by side
settings-diff-stacked = Stacked (old above new)
settings-keymap-heading = Shortcut keys
settings-keymap-help = Type one character in a field to use it for that action; it applies at once. A key that another action already uses on the same page is not saved. Keys are matched by the character they type (layout-independent).
settings-keymap-col-where = Where
settings-keymap-col-key = Key
settings-keymap-col-default = Default
settings-key-label = Key for: { $action }
settings-key-saved = { $action }: now “{ $key }”.
settings-key-empty = Type one character. The key stays “{ $key }”.
settings-key-invalid = Use one visible character, not a space. The key stays “{ $key }”.
settings-key-conflict = “{ $typed }” is already used for “{ $other }”. Not saved; the key stays “{ $key }”. Change the other action first or choose another key.
settings-key-is-default = (default)
settings-key-reset = Back to “{ $key }”
settings-key-reset-label = Back to “{ $key }”: { $action }
settings-keys-reset = Reset shortcut keys
settings-keys-reset-done = Shortcut keys reset to defaults.
settings-keys-changed = { $n ->
    [0] All keys are the defaults.
    [one] 1 key changed.
   *[other] { $n } keys changed.
}
settings-drafts-policy-on = Your administrator has set this server to delete unsent texts on this device when you sign out.
settings-drafts-policy-off = Signing out keeps unsent texts. Delete them here on a shared computer.
diff-page-layout = Layout
diff-page-layout-side = Side by side
diff-page-layout-stacked = Stacked
diff-page-cmd-side = Show old and new side by side
diff-page-cmd-stacked = Show old above new (stacked)
diff-page-position = Change { $n } of { $total }
diff-page-previous = Previous change
diff-page-next = Next change
diff-page-full-size = Drawing at full size
diff-page-table-side = Table view: { $side }
diff-page-side-empty = Nothing in this version.
trace-cmd-toggle = Switch between graph and table
trace-cmd-path = Go to the change path
trace-error-help = The graph is built from the stored analysis. If it stays unavailable, open the analysis: its evidence paths hold the same chain in words.
trace-summary-rule = Decided by
trace-summary-no-path = none reported
trace-summary-steps = { $n ->
    [one] 1 step
   *[other] { $n } steps
}
trace-summary-shown = Shown
trace-summary-counts = { $nodes } elements, { $edges } connections
trace-keys-off = Keys: Tab moves to the graph, arrow keys move between elements, Enter or Space shows an element's details.
