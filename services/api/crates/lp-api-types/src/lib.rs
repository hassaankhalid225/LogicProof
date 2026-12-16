//! Request/response types for the `/api/v1` HTTP API (ARCHITECTURE §13.1).
//!
//! Every type here is a JSON contract between `lp-server` and the web app. The web app mirrors
//! them by hand in `apps/web/src/api/types.ts` for this first slice (M7); generating OpenAPI 3.1
//! from these types (`schemas/openapi/v1.json`) is a follow-up (see `services/api/DESIGN_NOTES.md`
//! API-03).
//!
//! Rules: members are only ever added within v1 (additive changes); enums use kebab-case
//! spellings; errors are RFC 9457 problem documents ([`Problem`]) whose `code` is stable and doubles
//! as the Fluent message id suffix (`error-<code>`) in the web app.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Base path of the API.
pub const API_BASE: &str = "/api/v1";

/// Name of the request header that carries the CSRF token on state-changing requests.
pub const CSRF_HEADER: &str = "x-csrf-token";

/// Name of the session cookie over plain loopback HTTP.
pub const SESSION_COOKIE: &str = "lp_session";

/// Name of the session cookie behind TLS (`behind_tls`): the `__Host-` prefix makes browsers
/// accept it only from this origin with `Secure` and `Path=/`, so a sibling sub-domain cannot
/// plant one (cookie tossing; M8 review F-14).
pub const SESSION_COOKIE_TLS: &str = "__Host-lp_session";

/// A role held on one project (FR-081, ADR-0011). Admin is global and not a project role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// Reads results; no workflow actions.
    Viewer,
    /// Creates change analyses and submits them for review.
    Author,
    /// Reviews: may send an analysis back (rejected / needs analysis).
    SafetyReviewer,
    /// Approves impact analyses under the four-eyes policy.
    SafetyApprover,
    /// Releases (not used in this slice).
    ReleaseManager,
    /// Reads results and the audit log.
    Auditor,
}

impl Role {
    /// Every role, in a fixed order.
    pub const ALL: [Self; 6] = [
        Self::Viewer,
        Self::Author,
        Self::SafetyReviewer,
        Self::SafetyApprover,
        Self::ReleaseManager,
        Self::Auditor,
    ];

    /// The kebab-case spelling used on the wire and in the audit log.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Author => "author",
            Self::SafetyReviewer => "safety-reviewer",
            Self::SafetyApprover => "safety-approver",
            Self::ReleaseManager => "release-manager",
            Self::Auditor => "auditor",
        }
    }

    /// Parses the wire spelling.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == s)
    }
}

/// Workflow status of a change analysis (ARCHITECTURE §14 state diagram, first slice).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Created by the author; not yet submitted.
    Draft,
    /// Submitted; waiting for a decision.
    InReview,
    /// Approved by a safety approver; a signed record exists.
    Approved,
    /// Rejected by a reviewer or approver (rework needed).
    Rejected,
    /// A reviewer or approver needs more analysis before deciding.
    NeedsAnalysis,
}

impl Status {
    /// The kebab-case spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InReview => "in-review",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::NeedsAnalysis => "needs-analysis",
        }
    }
}

/// A workflow action on a change analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    /// Author submits the analysis for review.
    Submit,
    /// Approve the impact analysis (four-eyes, re-authentication, reason).
    Approve,
    /// Reject (reason required).
    Reject,
    /// Ask for more analysis (reason required).
    NeedsAnalysis,
}

impl Action {
    /// The kebab-case spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Submit => "submit",
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::NeedsAnalysis => "needs-analysis",
        }
    }
}

/// `POST /api/v1/session`: log in with a local account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    /// User name.
    pub username: String,
    /// Password (never logged, never stored).
    pub password: String,
}

/// The logged-in user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserInfo {
    /// Stable pseudonymous person id (ADR-0010): used in the audit log and records.
    pub actor_id: String,
    /// Login name.
    pub username: String,
    /// Name shown in the UI (identity register; never written to the audit chain).
    pub display_name: String,
    /// Global administrator (manages projects and roles; cannot review or approve).
    pub admin: bool,
    /// Disabled: cannot log in and holds no session (M8 review F-11).
    #[serde(default)]
    pub disabled: bool,
    /// The current password was set by another person (an administrator or the host
    /// operator), not by the account holder; the holder should change it (F-05, F-11).
    #[serde(default)]
    pub password_set_by_other: bool,
    /// Under the two-admin rule: the actor id of the administrator who asked for this
    /// account to become an administrator; a second, independent administrator must confirm
    /// (M8 re-check N-04). Absent when nothing is pending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_requested_by: Option<String>,
}

/// `GET /api/v1/session` and the answer to a successful login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    /// The user.
    pub user: UserInfo,
    /// Token to send in the `X-CSRF-Token` header on every state-changing request.
    pub csrf_token: String,
    /// Idle timeout of the session in seconds.
    pub idle_timeout_secs: u64,
    /// The site runs the two-admin rule (M8 re-check N-04): granting the administrator flag
    /// takes a second, independent administrator, and creations and role grants count as
    /// control in the four-eyes check. Shown so the UI can explain pending requests.
    #[serde(default)]
    pub two_admin_rule: bool,
}

/// A person as shown next to an action: pseudonymous id and display name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    /// Pseudonymous person id.
    pub actor_id: String,
    /// Display name.
    pub display_name: String,
}

/// One project in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSummary {
    /// Project id (`P-0001`).
    pub id: String,
    /// Name.
    pub name: String,
    /// Roles the caller holds on the project.
    pub my_roles: Vec<Role>,
    /// Number of change analyses.
    pub analyses: u32,
    /// Number of change analyses waiting for a decision.
    pub in_review: u32,
}

/// `POST /api/v1/projects` (admin).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateProject {
    /// Name, 1 to 120 characters.
    pub name: String,
    /// Folder under the input root that this project's analyses read from (M8 review F-08):
    /// analysis paths are then relative to it and cannot reach other projects' folders.
    /// Absent: the whole input root.
    #[serde(default)]
    pub input_folder: Option<String>,
}

/// `PUT /api/v1/projects/{id}/members/{username}` (admin): the roles replace the old ones; an
/// empty list removes the member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetMemberRoles {
    /// Roles on the project.
    pub roles: Vec<Role>,
}

/// A member of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    /// The person.
    pub person: Person,
    /// Login name.
    pub username: String,
    /// Roles on the project.
    pub roles: Vec<Role>,
}

/// Counts of verdicts over the confirmed safety functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VerdictCounts {
    /// Affected.
    pub affected: u32,
    /// Not affected.
    pub not_affected: u32,
    /// Unknown (never counted as not affected).
    pub unknown: u32,
}

/// One change analysis in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisSummary {
    /// Id (`CA-0001`), unique per server.
    pub id: String,
    /// Project id.
    pub project_id: String,
    /// Title given by the author.
    pub title: String,
    /// Workflow status.
    pub status: Status,
    /// Who created it.
    pub author: Person,
    /// Creation time (RFC 3339, UTC, server clock).
    pub created_at: String,
    /// Verdict counts.
    pub counts: VerdictCounts,
    /// Calls of unknown code that limit verdicts.
    pub unresolved_calls: u32,
}

/// `GET /api/v1/projects/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDetail {
    /// Id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Roles the caller holds.
    pub my_roles: Vec<Role>,
    /// Members (only for admins and members of the project).
    pub members: Vec<Member>,
    /// Change analyses, newest first.
    pub analyses: Vec<AnalysisSummary>,
    /// The caller may create change analyses (Author role).
    pub can_create_analysis: bool,
    /// Help text: server-side input root that analysis paths are relative to (shown as a name
    /// only, never as an absolute path), with the project's input folder if it has one.
    pub input_root_label: String,
    /// The project's input folder under the input root (F-08); `None`: the whole root.
    #[serde(default)]
    pub input_folder: Option<String>,
}

/// `POST /api/v1/projects/{id}/analyses`: paths are relative to the configured input root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateAnalysis {
    /// Title, 1 to 200 characters.
    pub title: String,
    /// Old (baseline) folder, relative to the input root.
    pub old_path: String,
    /// New (candidate) folder, relative to the input root.
    pub new_path: String,
    /// Safety-function register file (JSON), relative to the input root.
    pub register_path: String,
    /// Optional model hints file, relative to the input root.
    #[serde(default)]
    pub hints_path: Option<String>,
    /// Optional typed vendor-compare list (`logicproof.vendor-compare/1`, a LogicProof file a
    /// person types from the vendor compare; not a vendor format), relative to the input root.
    /// When given, it is reconciled with the changes and bound into the signed record.
    #[serde(default)]
    pub vendor_compare_path: Option<String>,
    /// Refused when given (`input.vendor-compare-typed-by`): the server records the signed-in
    /// author as the person who typed the vendor-compare list (ADR-0027 condition 3). Kept in
    /// the type so that an old client gets a clear error, not a silently ignored value.
    #[serde(default)]
    pub vendor_compare_typed_by: Option<String>,
}

/// State of an analysis job (`POST …/analyses` answers `202` with the job; the client polls
/// `GET …/jobs/{id}`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum JobState {
    /// Waiting for a free analyzer slot.
    Queued,
    /// The `lp-analyzer` process runs.
    Running,
    /// Finished: `analysis_id` names the new change analysis.
    Done,
    /// Failed: `error` says why.
    Failed,
}

/// Why an analysis job failed: a stable code (`input.register-invalid`, `analysis.timeout`,
/// `analysis.crashed`, `analysis.memory`, `analysis.output-too-large`,
/// `analysis.output-invalid`, `input.too-large`, …) and an English detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobError {
    /// Stable code (also a Fluent message id suffix in the web app).
    pub code: String,
    /// Detail text.
    pub detail: String,
}

/// An analysis job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisJob {
    /// Job id.
    pub id: String,
    /// Project id.
    pub project_id: String,
    /// State.
    pub state: JobState,
    /// When the job was accepted (RFC 3339).
    pub created_at: String,
    /// The change analysis created, once done.
    pub analysis_id: Option<String>,
    /// Why it failed, once failed.
    pub error: Option<JobError>,
}

/// The inputs of an analysis, as analysed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisInputs {
    /// Old folder (relative).
    pub old_path: String,
    /// New folder (relative).
    pub new_path: String,
    /// Register file (relative).
    pub register_path: String,
    /// Hints file (relative), if any.
    pub hints_path: Option<String>,
    /// Snapshot id of the old version.
    pub old_snapshot: String,
    /// Snapshot id of the new version.
    pub new_snapshot: String,
    /// Number of files read in the old version.
    pub old_files: u32,
    /// Number of files read in the new version.
    pub new_files: u32,
    /// The old version had blocking diagnostics.
    pub old_blocking: bool,
    /// The new version had blocking diagnostics.
    pub new_blocking: bool,
    /// Vendor-compare list (relative), if any.
    #[serde(default)]
    pub vendor_compare_path: Option<String>,
    /// Who typed the vendor-compare list, as bound into the record: the author's pseudonymous
    /// id for analyses created by this server version (free text for older ones).
    #[serde(default)]
    pub vendor_compare_typed_by: Option<String>,
    /// The person who typed the vendor-compare list, when `vendor_compare_typed_by` is the
    /// id of an account (the signed-in author).
    #[serde(default)]
    pub vendor_compare_typist: Option<Person>,
    /// Plain SHA-256 of the vendor-compare list file as bound into the record
    /// (`record-binding/2`, EV-17); `None` without a list and for analyses stored before the
    /// server kept it (the audit entry `import` has it as `vendor_compare_sha256`).
    #[serde(default)]
    pub vendor_compare_sha256: Option<String>,
}

/// Whether the caller may perform an action, and if not, why (stable code).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allowed {
    /// The action is allowed now.
    pub allowed: bool,
    /// Stable code of the first reason it is not (`four-eyes.author`, `rbac.role`, …).
    pub reason: Option<String>,
}

/// The actions available to the caller on an analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisActions {
    /// Submit for review.
    pub submit: Allowed,
    /// Approve.
    pub approve: Allowed,
    /// Reject.
    pub reject: Allowed,
    /// Needs analysis.
    pub needs_analysis: Allowed,
}

/// The four-eyes policy in force (FR-053; printed with every approval).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyInfo {
    /// Policy id.
    pub id: String,
    /// Policy version.
    pub version: u32,
    /// Role needed to approve.
    pub approver_role: Role,
    /// Roles that may reject or ask for more analysis.
    pub reviewer_roles: Vec<Role>,
    /// The author may decide on their own analysis (false by default; D-12).
    pub author_may_decide: bool,
    /// Re-authentication with the password is needed to approve.
    pub reauthentication: bool,
    /// Minimum number of characters of a reason.
    pub min_reason_chars: u32,
}

/// One step in the history of an analysis (also in the audit log).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Time (RFC 3339, UTC).
    pub at: String,
    /// Who.
    pub actor: Person,
    /// What: `created`, or an [`Action`] spelling.
    pub action: String,
    /// The role the actor acted in, if any.
    pub role: Option<Role>,
    /// Status after the step.
    pub status: Status,
    /// Reason given, if any.
    pub reason: Option<String>,
    /// Audit-log sequence number of the entry that records this step.
    pub audit_seq: u64,
}

/// The approval and the signed record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalInfo {
    /// Approver.
    pub approver: Person,
    /// Role the approver acted in.
    pub role: Role,
    /// Time of approval (RFC 3339, UTC, server clock).
    pub at: String,
    /// Reason.
    pub reason: String,
    /// Record hash (`record` kind) of the binding.
    pub record_hash: String,
    /// Plain SHA-256 of the signed record file.
    pub record_sha256: String,
    /// Key id of the server signing key.
    pub key_id: String,
    /// Policy id and version in force.
    pub policy: String,
    /// Plain SHA-256 of the signed approval statement (`approval/v1`); `None` for approvals
    /// made before the server issued approval statements.
    #[serde(default)]
    pub approval_sha256: Option<String>,
    /// Who set up the author's account at the time of approval (M8 review F-05); `None` for
    /// older approvals.
    #[serde(default)]
    pub author_account: Option<AccountHistory>,
    /// Who set up the approver's account at the time of approval (F-05).
    #[serde(default)]
    pub approver_account: Option<AccountHistory>,
    /// The sandbox of the re-run at approval time, from which the signed record was built
    /// (Q-AZ-5); `None` for approvals stored before it was recorded.
    #[serde(default)]
    pub sandbox: Option<AnalysisSandbox>,
}

/// One layer of the analyzer's operating-system sandbox and its state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxLayerState {
    /// Layer name (`rlimits`, `landlock-fs`, `seccomp`, `job-object`, ...).
    pub name: String,
    /// `enforced`, `partial`, `unavailable`, `failed` or `not-implemented`.
    pub state: String,
}

/// What one sandbox report says (shortened from `logicproof.analyzer-sandbox/2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxState {
    /// `linux`, `windows`, ...
    pub platform: String,
    /// `required` or `best-effort` (`analyzer.sandbox`).
    pub mode: String,
    /// Every core layer of the platform was enforced; `false` is a degraded sandbox.
    pub enforced: bool,
    /// Every layer, in the order the analyzer applies them.
    pub layers: Vec<SandboxLayerState>,
    /// The layers that were not enforced, as `name: why`.
    pub gaps: Vec<String>,
    /// Kernel (system name, release, machine), when reported.
    #[serde(default)]
    pub kernel: Option<String>,
    /// Landlock ABI of the kernel (Linux), when reported.
    #[serde(default)]
    pub landlock_abi: Option<u32>,
}

/// The operating-system sandbox an analysis ran in (`crates/lp-analyzer/DESIGN_NOTES.md`
/// AZ-09, Q-AZ-5), stored with the analysis and with its approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisSandbox {
    /// What the analyzer process reported for this job. **Self-attested** (M8 security
    /// review F-17): it is written by the process that parsed the customer files, so a
    /// compromised analyzer can claim anything here.
    pub job: SandboxState,
    /// What the server's own probe (`lp-analyzer sandbox-status`, run by the server at
    /// start-up) found: what this system can enforce, independent of any job.
    pub server_probe: SandboxState,
    /// When the server ran the probe (RFC 3339, server start-up).
    pub server_probe_at: String,
    /// The job's layers and states equal the probe's. `false` deserves a look: the job ran
    /// with a different sandbox than the system offered at start-up.
    pub matches_probe: bool,
    /// Always `true`: see [`AnalysisSandbox::job`].
    pub self_attested: bool,
}

/// Who set up an account (M8 review F-05): shown with an approval so that a reader sees when
/// one administrator controlled both accounts. `None` = not recorded (older state).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountHistory {
    /// Who created the account.
    pub created_by: Option<Person>,
    /// Who set the password in force.
    pub password_set_by: Option<Person>,
    /// Who granted the roles on the project.
    pub roles_granted_by: Option<Person>,
    /// Every administrator who controls the account, followed through the chain of password
    /// settings (and, under the two-admin rule, creations and role grants) to the root
    /// administrators (M8 re-check N-04). The four-eyes check compares these chains.
    #[serde(default)]
    pub controlled_by: Vec<Person>,
}

/// `GET /api/v1/projects/{pid}/analyses/{id}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisDetail {
    /// Summary.
    pub summary: AnalysisSummary,
    /// Inputs.
    pub inputs: AnalysisInputs,
    /// The analysis result: canonical JSON with members `impact`, `impact_hash`,
    /// `revalidation`, `revalidation_hash`, `register_hash`, `old_project_sem`,
    /// `new_project_sem` (the same document as `logicproof impact --json --revalidation`).
    pub result: serde_json::Value,
    /// Plain SHA-256 of the canonical result bytes as stored.
    pub result_sha256: String,
    /// Record hash of the binding (what an approval binds; FR-054).
    pub record_hash: String,
    /// History, oldest first.
    pub history: Vec<HistoryEntry>,
    /// What the caller may do.
    pub actions: AnalysisActions,
    /// The policy in force.
    pub policy: PolicyInfo,
    /// The approval, once approved.
    pub approval: Option<ApprovalInfo>,
    /// The operating-system sandbox the analysis ran in (Q-AZ-5); `None` for analyses
    /// stored before it was recorded.
    #[serde(default)]
    pub sandbox: Option<AnalysisSandbox>,
}

/// `POST /api/v1/projects/{pid}/analyses/{id}/decisions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionRequest {
    /// The action.
    pub action: Action,
    /// Reason (required for approve, reject and needs-analysis).
    #[serde(default)]
    pub reason: Option<String>,
    /// Password for re-authentication (required for approve).
    #[serde(default)]
    pub password: Option<String>,
    /// The approver confirms the approval statement (required for approve).
    #[serde(default)]
    pub statement_confirmed: bool,
}

/// `GET /api/v1/keys/server`: the public key that signs records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyInfo {
    /// Key id (SHA-256 of the public key).
    pub key_id: String,
    /// Public key, PEM.
    pub public_key_pem: String,
}

/// `GET /api/v1/audit/status`: the result of walking the audit chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditStatus {
    /// The chain verified.
    pub intact: bool,
    /// Number of entries.
    pub entries: u64,
    /// Hash of the last entry.
    pub head_hash: Option<String>,
    /// First broken entry, if any.
    pub detail: Option<String>,
}

/// `POST /api/v1/users` (admin): a new local account. The password is only ever sent in this
/// request; it is stored as an Argon2id hash and never returned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateUser {
    /// Login name: 1 to 64 characters `a-z A-Z 0-9 . _ -`, unique (case-insensitive).
    pub username: String,
    /// Display name, 1 to 120 characters.
    pub display_name: String,
    /// Initial password (at least 12 characters, not the user name).
    pub password: String,
    /// Global administrator.
    #[serde(default)]
    pub admin: bool,
}

/// `PUT /api/v1/users/{username}` (admin): disables or enables an account, or grants or
/// revokes the administrator flag (M8 review F-11). Not for the caller's own account. Every
/// change is audited (`user-update`) and ends the account's sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateUser {
    /// New disabled flag.
    #[serde(default)]
    pub disabled: Option<bool>,
    /// New administrator flag.
    #[serde(default)]
    pub admin: Option<bool>,
}

/// `PUT /api/v1/users/{username}/password` (admin): sets a new password for another account
/// (a reset). The holder should change it; until then, the account cannot be on both sides of
/// a four-eyes approval with another account whose password the same admin set (F-05).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResetPassword {
    /// New password (same rules as for a new account).
    pub password: String,
}

/// `PUT /api/v1/session/password`: the signed-in user changes their own password; the
/// current password is checked (with the login lockout). Ends the user's other sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePassword {
    /// Current password.
    pub current_password: String,
    /// New password (same rules as for a new account).
    pub new_password: String,
}

/// Number of change analyses per workflow status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StatusCounts {
    /// Draft.
    pub draft: u32,
    /// In review.
    pub in_review: u32,
    /// Approved.
    pub approved: u32,
    /// Rejected.
    pub rejected: u32,
    /// Needs analysis.
    pub needs_analysis: u32,
}

/// A safety function an analysis flags as affected or unknown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlaggedVerdict {
    /// The analysis.
    pub analysis: AnalysisSummary,
    /// Function id from the register.
    pub function_id: String,
    /// Function name.
    pub function_name: String,
    /// `affected` or `unknown`.
    pub verdict: String,
}

/// One project on the dashboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDashboard {
    /// Project id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Roles the caller holds.
    pub my_roles: Vec<Role>,
    /// The caller may read the project's analyses (false for admins without a role).
    pub can_read: bool,
    /// Analyses per status.
    pub status_counts: StatusCounts,
    /// Analyses in review on which the caller may decide now (approve, reject or send back),
    /// oldest first.
    pub waiting_for_me: Vec<AnalysisSummary>,
    /// The most recent affected and unknown verdicts, newest analysis first (at most 10).
    pub recent_flags: Vec<FlaggedVerdict>,
}

/// `GET /api/v1/dashboard`: the caller's projects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dashboard {
    /// Projects the caller is a member of (all projects for admins), by id.
    pub projects: Vec<ProjectDashboard>,
}

/// RFC 9457 problem document (`application/problem+json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// Problem type URI (`about:blank` or a LogicProof code URI).
    #[serde(rename = "type")]
    pub kind: String,
    /// Short English title.
    pub title: String,
    /// HTTP status.
    pub status: u16,
    /// Stable code; the web app shows the Fluent message `error-<code>`.
    pub code: String,
    /// English detail for logs and API users (never customer code, never secrets).
    pub detail: String,
    /// Further stable codes (e.g. every four-eyes rule that failed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub violations: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_round_trip() {
        for r in Role::ALL {
            assert_eq!(Role::parse(r.as_str()), Some(r));
            let json = serde_json::to_string(&r).unwrap();
            assert_eq!(json, format!("\"{}\"", r.as_str()));
        }
        assert_eq!(Role::parse("admin"), None);
    }

    #[test]
    fn status_and_action_spellings_match_serde() {
        for s in [
            Status::Draft,
            Status::InReview,
            Status::Approved,
            Status::Rejected,
            Status::NeedsAnalysis,
        ] {
            assert_eq!(
                serde_json::to_string(&s).unwrap(),
                format!("\"{}\"", s.as_str())
            );
        }
        for a in [
            Action::Submit,
            Action::Approve,
            Action::Reject,
            Action::NeedsAnalysis,
        ] {
            assert_eq!(
                serde_json::to_string(&a).unwrap(),
                format!("\"{}\"", a.as_str())
            );
        }
    }

    #[test]
    fn requests_reject_unknown_fields() {
        let r: Result<LoginRequest, _> =
            serde_json::from_str(r#"{"username":"a","password":"b","admin":true}"#);
        assert!(r.is_err());
        let d: DecisionRequest = serde_json::from_str(r#"{"action":"submit"}"#).unwrap();
        assert_eq!(d.action, Action::Submit);
        assert!(!d.statement_confirmed);
    }
}
