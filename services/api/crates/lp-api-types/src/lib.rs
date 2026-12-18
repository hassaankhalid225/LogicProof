//! Request/response types for the `/api/v1` HTTP API (ARCHITECTURE §13.1).
//!
//! Every type here is a JSON contract between `lp-server` and the web app. The web app mirrors
//! them by hand in `apps/web/src/api/types.ts`. The OpenAPI 3.1 document
//! `services/api/openapi.json` describes them (hand-written; `services/api/tests/openapi.rs`
//! checks it against the router and validates real responses; `services/api/DESIGN_NOTES.md`
//! API-03). A change here must change the document too.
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
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent account flags of a wire type, not a state machine"
)]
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
    /// A single sign-on identity is linked to the account (ADR-0041).
    #[serde(default)]
    pub sso_linked: bool,
    /// The account has a local password (accounts created from a single sign-on request
    /// have none and sign in only through the identity provider).
    #[serde(default = "yes")]
    pub has_password: bool,
}

const fn yes() -> bool {
    true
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
    /// How this session was authenticated: `password` or `sso` (ADR-0041). An `sso` session
    /// re-authenticates for approvals at the identity provider, not with a password.
    #[serde(default = "password_method")]
    pub auth_method: String,
    /// Site policy (server config `clear_drafts_on_sign_out`, ADR-0052): the web app deletes
    /// the unsent texts it keeps in this browser when the person signs out.
    #[serde(default)]
    pub clear_drafts_on_sign_out: bool,
}

fn password_method() -> String {
    "password".to_owned()
}

/// `GET /api/v1/sso`: whether single sign-on is configured (no authentication needed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SsoInfo {
    /// Single sign-on is configured.
    pub enabled: bool,
    /// Name of the identity provider for the button ("Sign in with …").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

/// `GET /api/v1/session/reauth`: the state of the identity-provider re-authentication of an
/// `sso` session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReauthStatus {
    /// A fresh sign-in at the provider (at most 5 minutes old) is held for the next approval.
    pub fresh: bool,
}

/// `GET /api/v1/session/sso`: the single sign-on identities linked to the signed-in account
/// (ADR-0056 §2). The account holds at most one link today; a list keeps the shape stable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedIdentities {
    /// The linked identities (none or one).
    pub identities: Vec<LinkedIdentity>,
    /// The account has a local password: it can unlink, and link with the password as proof.
    pub has_password: bool,
}

/// One linked identity, as its holder sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedIdentity {
    /// The provider's issuer URL.
    pub issuer: String,
    /// The provider's subject identifier of the person (the holder's own).
    pub subject: String,
    /// The configured provider name when the issuer is the configured one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// When it was linked (RFC 3339).
    pub linked_at: String,
    /// Who linked it: `self` (the holder, with password proof), `administrator` (an
    /// administrator created the account from a sign-in request) or `just-in-time` (created
    /// at the first sign-in).
    pub linked_by: String,
}

/// `POST /api/v1/session/sso/link`: the account holder's password, as proof before a link
/// starts (ADR-0056 §2; internal review OIDC-R-08).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkProof {
    /// The account's current password.
    pub password: String,
}

/// `DELETE /api/v1/session` of an `sso` session when the provider offers RP-initiated logout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogoutInfo {
    /// Where to send the browser to end the session at the identity provider too.
    pub idp_logout_url: String,
}

/// `GET /api/v1/sso/requests` (admin): someone signed in through the identity provider with an
/// identity no account is linked to (provisioning `admin-approval`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SsoRequestInfo {
    /// Request id.
    pub id: String,
    /// Issuer of the identity.
    pub issuer: String,
    /// Subject at the issuer (opaque, stable).
    pub subject: String,
    /// Name the provider sent (a hint only; never used to identify).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_hint: Option<String>,
    /// User name the provider sent (a hint only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username_hint: Option<String>,
    /// E-mail the provider sent (a hint only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_hint: Option<String>,
    /// First attempt (RFC 3339).
    pub first_at: String,
    /// Last attempt (RFC 3339).
    pub last_at: String,
    /// Attempts so far.
    pub attempts: u32,
}

/// `POST /api/v1/sso/requests/{id}/account` (admin): create an account for the identity of a
/// request. The account has no roles and no password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateSsoAccount {
    /// Login name (the account rules of local accounts).
    pub username: String,
    /// Display name.
    pub display_name: String,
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
/// `analysis.output-invalid`, `input.too-large`, `analysis.too-large`, …) and an English detail.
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
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Record or change the disposition of a finding (ADR-0034). Absent from older servers.
    #[serde(default)]
    pub disposition: Allowed,
    /// Comment on a finding (FR-056). Absent from older servers.
    #[serde(default)]
    pub comment: Allowed,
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
    /// The approver may approve an analysis in which they recorded or last changed the
    /// disposition of a blocking finding (false by default: four-eyes per disposition,
    /// ADR-0034 Q-34-2; the site switch gives the policy its own id). Absent from older
    /// servers.
    #[serde(default)]
    pub approver_may_disposition: bool,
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
    /// Version of the signed approval statement (`approval/3` binds the dispositions,
    /// ADR-0034); `None` for approvals stored before it was recorded (`approval/2` or older).
    #[serde(default)]
    pub statement_version: Option<u8>,
    /// Plain SHA-256 of the canonical disposition list the approval binds
    /// (`logicproof.dispositions/1`); `None` before `approval/3`.
    #[serde(default)]
    pub dispositions_sha256: Option<String>,
    /// Set when the approval was invalidated by a later change (FR-054): it then appears in
    /// [`AnalysisDetail::superseded_approvals`], not as the current approval.
    #[serde(default)]
    pub invalidated: Option<Invalidation>,
}

/// Why an approval no longer stands (FR-054).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invalidation {
    /// When (RFC 3339, server clock).
    pub at: String,
    /// Who made the change.
    pub by: Person,
    /// What changed: `disposition` (a finding's disposition was recorded or changed) or
    /// `rule-set` (the server's safety rule set is not the one the analysis ran, ADR-0038).
    pub change: String,
    /// The finding whose disposition changed, if the change is about one.
    #[serde(default)]
    pub finding_id: Option<String>,
    /// Audit-log sequence number of the `invalidation` entry.
    pub audit_seq: u64,
}

/// Where a finding that needs a disposition comes from (ADR-0034).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FindingSource {
    /// A difference between the typed vendor-compare list and LogicProof (R1–R4, FR-040).
    Reconciliation,
    /// A safety-function verdict other than not affected (FR-052).
    Verdict,
    /// A safety rule-check finding (FR-041; `impact.rules.findings`, ADR-0038).
    Rule,
}

impl FindingSource {
    /// The kebab-case spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reconciliation => "reconciliation",
            Self::Verdict => "verdict",
            Self::Rule => "rule",
        }
    }
}

/// The disposition of a finding (ADR-0034; PRD J3 step 5, FR-040, FR-052).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DispositionKind {
    /// "Change confirmed": the finding is correct and the change it shows is intended; the
    /// review handles it (affected function agreed, difference explained by a real change).
    /// On a rule finding: "Accepted deviation", the flag is right and the pattern is
    /// intended; it needs a justification of at least one sentence (FR-041, ADR-0038).
    Confirmed,
    /// "Not relevant": the finding needs no action, with a justification of at least one
    /// sentence (FR-052).
    NotRelevant,
    /// "Product defect": LogicProof is wrong here (for R1: a vendor-listed change LogicProof
    /// missed, FR-040 P0). Logged as a `product-defect` audit entry.
    ProductDefect,
}

impl DispositionKind {
    /// Every kind, in display order.
    pub const ALL: [Self; 3] = [Self::Confirmed, Self::NotRelevant, Self::ProductDefect];

    /// The kebab-case spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Confirmed => "confirmed",
            Self::NotRelevant => "not-relevant",
            Self::ProductDefect => "product-defect",
        }
    }

    /// Parses the kebab-case spelling.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

/// A recorded disposition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispositionInfo {
    /// The disposition.
    pub kind: DispositionKind,
    /// Justification as entered (empty where none is required).
    pub justification: String,
    /// Who recorded it.
    pub by: Person,
    /// The role they acted in.
    pub role: Option<Role>,
    /// When (RFC 3339, server clock).
    pub at: String,
    /// Audit-log sequence number of the `disposition` entry.
    pub audit_seq: u64,
}

/// A comment on a finding (FR-056): plain text, shown as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentInfo {
    /// Who wrote it.
    pub by: Person,
    /// When (RFC 3339, server clock).
    pub at: String,
    /// The text (plain text; never interpreted as HTML or markdown).
    pub text: String,
    /// Project members it mentions (`@username`); each got an in-app notification.
    pub mentions: Vec<Person>,
    /// Audit-log sequence number of the `comment` entry (the comment's id).
    pub audit_seq: u64,
}

/// A finding of the analysis that needs a disposition (ADR-0034).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingInfo {
    /// Stable id derived from the finding's canonical content (`f-` + SHA-256 hex).
    pub id: String,
    /// Source.
    pub source: FindingSource,
    /// Kind within the source (`R1`..`R4`; `affected`, `unknown`).
    pub kind: String,
    /// Block name, function id, or the flagged location of a rule finding.
    pub subject: String,
    /// What the analysis says (engine text, English).
    pub text: String,
    /// For a rule finding: its id in the rule report (`RF-…`, listed in `record-binding/3`);
    /// the details are in `result.impact.rules.findings`. Absent for other sources.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_finding_id: Option<String>,
    /// Candidate explanations (RC-05): offered, never applied automatically.
    pub candidates: Vec<String>,
    /// Submission and approval are refused while it has no disposition.
    pub blocking: bool,
    /// The dispositions this finding accepts.
    pub allowed: Vec<DispositionKind>,
    /// The dispositions that need a justification (FR-040, FR-052).
    pub justification_required: Vec<DispositionKind>,
    /// The disposition in force, if any.
    pub disposition: Option<DispositionInfo>,
    /// Comments, oldest first.
    pub comments: Vec<CommentInfo>,
}

/// How far the findings are dispositioned ("N of M findings dispositioned").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingsStatus {
    /// Number of findings.
    pub total: u32,
    /// Number of blocking findings.
    pub blocking: u32,
    /// Number of findings with a disposition.
    pub dispositioned: u32,
    /// Ids of the blocking findings without a disposition (submission and approval are
    /// refused while any is left).
    pub open_blocking: Vec<String>,
    /// Plain SHA-256 of the canonical disposition list in force (`logicproof.dispositions/1`):
    /// what an approval now would bind. The approval request may send it back
    /// (`DecisionRequest::dispositions_sha256`) so that the server refuses to sign
    /// dispositions the approver did not see.
    pub dispositions_sha256: String,
}

/// `PUT …/analyses/{aid}/findings/{fid}/disposition`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DispositionRequest {
    /// The disposition.
    pub kind: DispositionKind,
    /// Justification (required for `not-relevant`, `product-defect`, and for every
    /// reconciliation finding; at least one sentence for `not-relevant`).
    #[serde(default)]
    pub justification: Option<String>,
}

/// `POST …/analyses/{aid}/findings/{fid}/comments`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentRequest {
    /// Plain text, 1 to 2000 characters, no control characters except line breaks. `@username`
    /// mentions a project member.
    pub text: String,
}

/// What an in-app notification is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationKind {
    /// Someone mentioned the user in a comment on a finding (FR-056).
    Mention,
}

/// An in-app notification (no e-mail).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    /// Id, unique per user.
    pub id: u64,
    /// Kind.
    pub kind: NotificationKind,
    /// When (RFC 3339, server clock).
    pub at: String,
    /// Who caused it.
    pub by: Person,
    /// Project id.
    pub project_id: String,
    /// Analysis id.
    pub analysis_id: String,
    /// Finding id, for a comment on a finding.
    pub finding_id: Option<String>,
    /// The start of the comment (plain text, at most 200 characters).
    pub excerpt: String,
    /// The user marked it as read.
    pub read: bool,
}

/// `GET /api/v1/notifications`: the caller's notifications, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationList {
    /// Number of unread notifications.
    pub unread: u32,
    /// Notifications, newest first (the newest 200 are kept).
    pub items: Vec<Notification>,
}

/// `POST /api/v1/notifications/read`: marks notifications as read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkNotificationsRead {
    /// Ids to mark.
    #[serde(default)]
    pub ids: Vec<u64>,
    /// Mark every notification.
    #[serde(default)]
    pub all: bool,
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
    /// Findings that need a disposition (ADR-0034), in result order. Empty when the result
    /// cannot be read (then `findings_status` is `None` and nothing can be submitted).
    #[serde(default)]
    pub findings: Vec<FindingInfo>,
    /// How far the findings are dispositioned.
    #[serde(default)]
    pub findings_status: Option<FindingsStatus>,
    /// Approvals invalidated by a later change (FR-054), oldest first.
    #[serde(default)]
    pub superseded_approvals: Vec<ApprovalInfo>,
    /// The safety rule set the analysis ran (`None`: it ran without the rule checks, before
    /// ADR-0038), and whether it is the server's rule set now.
    #[serde(default)]
    pub rule_set: Option<RuleSetInfo>,
}

/// A safety rule set (lp-rules `logicproof.rule-set/1`) as an analysis ran it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleSetInfo {
    /// Rule-set id (`logicproof.safety-rules`).
    pub id: String,
    /// Rule-set version (`2026.1`).
    pub version: String,
    /// Content hash of the rule set.
    pub content_hash: String,
    /// The server runs this rule set now. When `false`, the analysis cannot be approved
    /// (`rule-set.changed`, FR-054); a new change analysis is needed.
    pub current: bool,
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
    /// For approve: the `findings_status.dispositions_sha256` the approver saw. When given and
    /// the dispositions changed since, the approval is refused (`409 dispositions.changed`).
    #[serde(default)]
    pub dispositions_sha256: Option<String>,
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
    /// Finding ids the refusal is about (`disposition.missing`: the blocking findings without
    /// a disposition).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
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
        let r: Result<DispositionRequest, _> =
            serde_json::from_str(r#"{"kind":"confirmed","by":"someone"}"#);
        assert!(r.is_err());
        let r: Result<CommentRequest, _> = serde_json::from_str(r#"{"text":"a","html":true}"#);
        assert!(r.is_err());
    }

    #[test]
    fn disposition_kinds_round_trip() {
        for k in DispositionKind::ALL {
            assert_eq!(DispositionKind::parse(k.as_str()), Some(k));
            assert_eq!(
                serde_json::to_string(&k).unwrap(),
                format!("\"{}\"", k.as_str())
            );
        }
        for s in [
            FindingSource::Reconciliation,
            FindingSource::Verdict,
            FindingSource::Rule,
        ] {
            assert_eq!(
                serde_json::to_string(&s).unwrap(),
                format!("\"{}\"", s.as_str())
            );
        }
        assert_eq!(DispositionKind::parse("agree"), None);
    }
}
