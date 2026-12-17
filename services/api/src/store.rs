//! Workflow state and the content-addressed object store of the first slice.
//!
//! - `state.json`: users (identity register: names live only here, never in the audit chain),
//!   projects with per-project roles, change analyses and their history. Written atomically
//!   (temporary file, `fsync`, rename). PostgreSQL replaces it later (ADR-0007; `DESIGN_NOTES.md`
//!   API-02).
//! - `objects/ab/cdef…`: immutable blobs keyed by the plain SHA-256 of their bytes (results,
//!   signed records), written with temporary file + `fsync` + rename (ARCHITECTURE §12.1).

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

use lp_api_types::{AnalysisSandbox, DispositionKind, Role, Status};
use serde::{Deserialize, Serialize};

/// State file schema.
pub const STATE_SCHEMA: &str = "logicproof.server-state/1";

/// A local account (identity register entry).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    /// Login name (unique, case-insensitive).
    pub username: String,
    /// Pseudonymous person id.
    pub actor_id: String,
    /// Display name.
    pub display_name: String,
    /// Argon2id PHC string.
    pub password_hash: String,
    /// Global admin.
    pub admin: bool,
    /// Disabled accounts cannot log in and hold no session (M8 review F-11).
    #[serde(default)]
    pub disabled: bool,
    /// Who created the account: an admin's person id, or `lp-server.local-operator` for the
    /// offline `user-add` (M8 review F-05; absent in older state files).
    #[serde(default)]
    pub created_by: Option<String>,
    /// Who set the current password: the creating or resetting admin (or the local
    /// operator), or the person themselves after a password change (F-05, F-11).
    #[serde(default)]
    pub password_set_by: Option<String>,
    /// Who granted the admin flag in force: the creating or granting admin, both admins under
    /// the two-admin rule (requester, then confirmer), or `lp-server.local-operator` (M8
    /// re-check N-04). Empty for non-admins and in older state files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub admin_granted_by: Vec<String>,
    /// Under the two-admin rule: the admin who asked for this account to become an admin,
    /// waiting for a second admin's confirmation (N-04).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_requested_by: Option<String>,
    /// The single sign-on identity linked to the account (ADR-0041): `(issuer, subject)`,
    /// never an e-mail address or a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sso: Option<SsoLink>,
}

/// A link between an account and an identity at the identity provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SsoLink {
    /// `iss`.
    pub issuer: String,
    /// `sub`.
    pub subject: String,
    /// Who bound the identity to the account: the account holder (self-link), the
    /// administrator who created the account from a sign-in request (counts like setting a
    /// password in the four-eyes check, F-05), or none (just-in-time provisioning).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_by: Option<String>,
    /// When (RFC 3339).
    pub linked_at: String,
}

/// A sign-in with an identity no account is linked to, waiting for an administrator
/// (provisioning `admin-approval`, ADR-0041).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SsoRequest {
    /// `iss`.
    pub issuer: String,
    /// `sub`.
    pub subject: String,
    /// Display hints from the ID token (never used to identify).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_hint: Option<String>,
    /// Display hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username_hint: Option<String>,
    /// Display hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_hint: Option<String>,
    /// First attempt (RFC 3339).
    pub first_at: String,
    /// Last attempt (RFC 3339).
    pub last_at: String,
    /// Attempts.
    pub attempts: u32,
}

/// Sign-in requests kept at most (the oldest go first).
pub const MAX_SSO_REQUESTS: usize = 200;

/// A project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// Id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Roles per person id.
    pub members: BTreeMap<String, Vec<Role>>,
    /// Who set each member's current roles (an admin's person id; M8 review F-05).
    #[serde(default)]
    pub granted_by: BTreeMap<String, String>,
    /// Folder under the input root this project's analyses read from (M8 review F-08);
    /// `None`: the whole input root.
    #[serde(default)]
    pub input_folder: Option<String>,
}

/// One step of an analysis's history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// Time (RFC 3339).
    pub at: String,
    /// Person id.
    pub actor_id: String,
    /// `created` or an action spelling.
    pub action: String,
    /// Role acted in.
    pub role: Option<Role>,
    /// Status after.
    pub status: Status,
    /// Reason.
    pub reason: Option<String>,
    /// Audit-log sequence number.
    pub audit_seq: u64,
}

/// The approval of an analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Approval {
    /// Approver's person id.
    pub approver_id: String,
    /// Role.
    pub role: Role,
    /// Time.
    pub at: String,
    /// Reason.
    pub reason: String,
    /// Record hash.
    pub record_hash: String,
    /// SHA-256 of the signed record file (object key).
    pub record_sha256: String,
    /// Signing key id.
    pub key_id: String,
    /// Policy label.
    pub policy: String,
    /// SHA-256 of the signed approval statement (object key); absent for approvals of the
    /// first slice.
    #[serde(default)]
    pub approval_sha256: Option<String>,
    /// Account history of the author at approval time (M8 review F-05).
    #[serde(default)]
    pub author_account: Option<AccountHistory>,
    /// Account history of the approver at approval time (F-05).
    #[serde(default)]
    pub approver_account: Option<AccountHistory>,
    /// The sandbox of the re-run the signed record was built from (Q-AZ-5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<AnalysisSandbox>,
    /// Version of the signed approval statement (3 since ADR-0034); absent for older ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statement_version: Option<u8>,
    /// SHA-256 of the canonical disposition list the approval binds (`approval/3`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispositions_sha256: Option<String>,
    /// Set when a later change invalidated the approval (FR-054).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalidated: Option<Invalidation>,
}

/// Why an approval was invalidated (FR-054).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invalidation {
    /// When.
    pub at: String,
    /// Who made the change.
    pub by: String,
    /// What changed (`disposition`, `rule-set`).
    pub change: String,
    /// The finding, if the change is about one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finding_id: Option<String>,
    /// Audit-log sequence number of the `invalidation` entry.
    pub audit_seq: u64,
}

/// The disposition of one finding (ADR-0034).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disposition {
    /// The finding's source (`reconciliation`, `verdict`, `rule`), as derived from the result.
    pub source: String,
    /// The finding's kind (`R1`, `affected`, ...).
    pub finding_kind: String,
    /// The finding's subject (block name or function id), for logs and messages.
    pub subject: String,
    /// The disposition.
    pub kind: DispositionKind,
    /// Justification as entered, trimmed (may be empty where allowed).
    pub justification: String,
    /// Person id.
    pub by: String,
    /// Role acted in.
    pub role: Role,
    /// Time.
    pub at: String,
    /// Audit-log sequence number of the `disposition` entry.
    pub audit_seq: u64,
    /// Who first recorded a disposition of this finding, when another person changed it
    /// later (four-eyes per disposition, ADR-0034 Q-34-2). Absent when it is `by`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_by: Option<String>,
}

/// A comment on a finding (FR-056).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    /// Finding id.
    pub finding_id: String,
    /// Person id.
    pub by: String,
    /// Time.
    pub at: String,
    /// Plain text, trimmed.
    pub text: String,
    /// Person ids of the project members it mentions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<String>,
    /// Audit-log sequence number of the `comment` entry.
    pub audit_seq: u64,
}

/// An in-app notification (FR-056; no e-mail).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    /// Id, unique on the server.
    pub id: u64,
    /// `mention`.
    pub kind: String,
    /// Time.
    pub at: String,
    /// Who caused it (person id).
    pub by: String,
    /// Project id.
    pub project_id: String,
    /// Analysis id.
    pub analysis_id: String,
    /// Finding id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finding_id: Option<String>,
    /// Start of the comment.
    pub excerpt: String,
    /// Read.
    #[serde(default)]
    pub read: bool,
}

/// Who set up an account: person ids (or `lp-server.local-operator`); `None` = not recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountHistory {
    /// Who created the account.
    pub created_by: Option<String>,
    /// Who set the password in force.
    pub password_set_by: Option<String>,
    /// Who granted the roles on the project.
    pub roles_granted_by: Option<String>,
    /// Every administrator who controls the account through a chain of password settings
    /// (and, under the two-admin rule, creations and role grants), followed through the
    /// administrators' own accounts to the root administrators added offline (M8 re-check
    /// N-04). Sorted; absent in approvals stored before it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controlled_by: Vec<String>,
}

/// A function an analysis flags as affected or unknown (for the dashboard).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flagged {
    /// Function id.
    pub id: String,
    /// Function name.
    pub name: String,
    /// `affected` or `unknown`.
    pub verdict: String,
}

/// A change analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Analysis {
    /// Id.
    pub id: String,
    /// Project id.
    pub project_id: String,
    /// Title.
    pub title: String,
    /// Author's person id.
    pub author_id: String,
    /// Creation time.
    pub created_at: String,
    /// Status.
    pub status: Status,
    /// Old folder (relative to the input root).
    pub old_path: String,
    /// New folder.
    pub new_path: String,
    /// Register file.
    pub register_path: String,
    /// Hints file.
    pub hints_path: Option<String>,
    /// Vendor-compare list file.
    #[serde(default)]
    pub vendor_compare_path: Option<String>,
    /// Who typed the vendor-compare list, as stated.
    #[serde(default)]
    pub vendor_compare_typed_by: Option<String>,
    /// Plain SHA-256 of the vendor-compare list file bound into the record (EV-17); absent in
    /// analyses stored before it was kept here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor_compare_sha256: Option<String>,
    /// Snapshot ids.
    pub old_snapshot: String,
    /// Snapshot id of the new version.
    pub new_snapshot: String,
    /// Files read per version.
    pub old_files: u32,
    /// Files read in the new version.
    pub new_files: u32,
    /// Blocking diagnostics per version.
    pub old_blocking: bool,
    /// Blocking diagnostics in the new version.
    pub new_blocking: bool,
    /// SHA-256 of the canonical result object.
    pub result_sha256: String,
    /// Record hash of the binding at analysis time.
    pub record_hash: String,
    /// Verdict counts: affected, not affected, unknown.
    pub counts: (u32, u32, u32),
    /// Unresolved calls.
    pub unresolved_calls: u32,
    /// Person ids that took a review action.
    pub reviewer_ids: Vec<String>,
    /// History.
    pub history: Vec<Step>,
    /// Approval, once approved.
    pub approval: Option<Approval>,
    /// Functions flagged affected or unknown (absent in state files of the first slice).
    #[serde(default)]
    pub flagged: Vec<Flagged>,
    /// The operating-system sandbox the analysis ran in: the analyzer's self-attested report
    /// next to the server's start-up probe (Q-AZ-5; absent in older state files).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<AnalysisSandbox>,
    /// Dispositions by finding id (ADR-0034). Absent in older state files; written only when
    /// not empty, so an older state re-serialises to the same bytes (its seal stays valid).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dispositions: BTreeMap<String, Disposition>,
    /// Comments on findings, oldest first (FR-056).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
    /// Approvals invalidated by a later change, oldest first (FR-054).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub superseded_approvals: Vec<Approval>,
    /// The safety rule set the analysis ran, as its record binds it (`record-binding/3`,
    /// ADR-0038). Absent for analyses that ran without the rule checks (older servers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_set: Option<RuleSetRef>,
}

/// A safety rule set: id, version and content hash (lp-rules `logicproof.rule-set/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleSetRef {
    /// Rule-set id.
    pub id: String,
    /// Rule-set version.
    pub version: String,
    /// Content hash (hex).
    pub content_hash: String,
}

impl RuleSetRef {
    /// The rule set a record binding names (record-binding/3).
    pub fn of(r: &lp_evidence::RulesBinding) -> Self {
        Self {
            id: r.set_id.clone(),
            version: r.set_version.clone(),
            content_hash: r.content_hash.to_hex(),
        }
    }
}

/// The whole persisted state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// [`STATE_SCHEMA`].
    pub schema: String,
    /// Users by person id.
    pub users: BTreeMap<String, User>,
    /// Projects by id.
    pub projects: BTreeMap<String, Project>,
    /// Analyses by id.
    pub analyses: BTreeMap<String, Analysis>,
    /// Last project number handed out.
    pub next_project: u32,
    /// Last analysis number handed out.
    pub next_analysis: u32,
    /// In-app notifications per person id, oldest first (FR-056; at most
    /// [`MAX_NOTIFICATIONS`] per person).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notifications: BTreeMap<String, Vec<Notification>>,
    /// Last notification id handed out.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub next_notification: u64,
    /// Releases by id (PRD J5; ADR-0040). Absent in older state files; written only when not
    /// empty, so an older state re-serialises to the same bytes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub releases: BTreeMap<String, crate::release::Release>,
    /// Last release number handed out.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub next_release: u64,
    /// Serial assignment events per project id, in order (FR-064).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub serials: BTreeMap<String, Vec<lp_pack::SerialEvent>>,
    /// Recorded tests per analysis id (PRD J5 step 4).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tests: BTreeMap<String, crate::release::StoredTests>,
    /// Single sign-on requests by id (`sso-` + SHA-256 prefix of issuer and subject).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sso_requests: BTreeMap<String, SsoRequest>,
}

/// Notifications kept per person (the oldest are dropped).
pub const MAX_NOTIFICATIONS: usize = 200;

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde skip_serializing_if signature"
)]
const fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl Default for State {
    fn default() -> Self {
        Self {
            schema: STATE_SCHEMA.to_owned(),
            users: BTreeMap::new(),
            projects: BTreeMap::new(),
            analyses: BTreeMap::new(),
            next_project: 0,
            next_analysis: 0,
            notifications: BTreeMap::new(),
            next_notification: 0,
            releases: BTreeMap::new(),
            next_release: 0,
            serials: BTreeMap::new(),
            tests: BTreeMap::new(),
            sso_requests: BTreeMap::new(),
        }
    }
}

impl State {
    /// Loads `state.json` from `dir`, or an empty state if there is none.
    ///
    /// # Errors
    /// Unreadable or invalid file.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let p = dir.join("state.json");
        match std::fs::read(&p) {
            Ok(b) => Self::parse(&b, &p),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", p.display())),
        }
    }

    /// Parses the bytes of a state file (`path` only names it in errors).
    ///
    /// # Errors
    /// Invalid file.
    pub fn parse(b: &[u8], path: &Path) -> Result<Self, String> {
        let s: Self = serde_json::from_slice(b).map_err(|e| format!("{}: {e}", path.display()))?;
        if s.schema != STATE_SCHEMA {
            return Err(format!("{}: unknown schema {:?}", path.display(), s.schema));
        }
        Ok(s)
    }

    /// The bytes of `state.json`.
    ///
    /// # Errors
    /// Serialisation errors.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(self).map_err(|e| e.to_string())
    }

    /// The account linked to the identity `(issuer, subject)`.
    pub fn user_by_sso(&self, issuer: &str, subject: &str) -> Option<&User> {
        self.users.values().find(|u| {
            u.sso
                .as_ref()
                .is_some_and(|l| l.issuer == issuer && l.subject == subject)
        })
    }

    /// The user with this login name (case-insensitive).
    pub fn user_by_name(&self, username: &str) -> Option<&User> {
        self.users
            .values()
            .find(|u| u.username.eq_ignore_ascii_case(username))
    }

    /// Roles of a person on a project.
    pub fn roles(&self, project_id: &str, actor_id: &str) -> Vec<Role> {
        self.projects
            .get(project_id)
            .and_then(|p| p.members.get(actor_id))
            .cloned()
            .unwrap_or_default()
    }

    /// Display name of a person id (or the id itself for an unknown person).
    pub fn display_name(&self, actor_id: &str) -> String {
        self.users
            .get(actor_id)
            .map_or_else(|| actor_id.to_owned(), |u| u.display_name.clone())
    }
}

/// Creates a folder (and its parents) that only the service user can open (`0700` on Unix;
/// M8 review F-09: the process umask is not relied on).
///
/// # Errors
/// I/O errors.
pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        b.mode(0o700);
    }
    b.create(path)
}

/// Options that create a file only the service user can read (`0600` on Unix; F-09).
pub fn private_file() -> std::fs::OpenOptions {
    #[cfg_attr(not(unix), allow(unused_mut, reason = "only Unix sets a mode"))]
    let mut o = std::fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        o.mode(0o600);
    }
    o
}

/// Writes `bytes` to `path` via a temporary file, `fsync` and rename.
///
/// # Errors
/// I/O errors.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let tmp = dir.join(format!(
        ".{}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file")
    ));
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    {
        let mut f = private_file()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)
            .map_err(err)?;
        f.write_all(bytes)
            .and_then(|()| f.sync_all())
            .map_err(err)?;
    }
    std::fs::rename(&tmp, path).map_err(err)?;
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// Renames `from` to `to` and syncs the folder.
///
/// # Errors
/// I/O errors.
pub fn rename_synced(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to).map_err(|e| format!("{}: {e}", to.display()))?;
    if let Ok(d) = std::fs::File::open(to.parent().unwrap_or_else(|| Path::new("."))) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// The content-addressed object store: `lp-cas` rooted at the data folder (ADR-0040,
/// ADR-0044), so `objects/ab/cdef…` written by earlier servers (stored as they are) are read
/// unchanged, and new objects are Zstandard-compressed at rest where that saves space. The
/// key is always the plain SHA-256 of the uncompressed bytes. Both stores keep their objects
/// here; PostgreSQL holds only the keys (ADR-0007).
#[derive(Debug, Clone)]
pub struct Objects {
    cas: lp_cas::Store,
}

impl Objects {
    /// The store under `dir/objects` (temporary files in `dir/tmp`).
    ///
    /// # Errors
    /// The folders cannot be created, or are links.
    pub fn open(dir: &Path) -> Result<Self, String> {
        Ok(Self {
            cas: lp_cas::Store::open(dir).map_err(|e| e.to_string())?,
        })
    }

    /// Stores `bytes`; returns the SHA-256 hex key. Storing the same bytes twice is a no-op.
    ///
    /// # Errors
    /// I/O errors.
    pub fn put(&self, bytes: &[u8]) -> Result<String, String> {
        self.cas
            .put(bytes, lp_cas::Compression::Auto)
            .map(|k| k.to_hex())
            .map_err(|e| e.to_string())
    }

    /// Reads an object and checks its hash.
    ///
    /// # Errors
    /// Missing object or hash mismatch (integrity error).
    pub fn get(&self, key: &str) -> Result<Vec<u8>, String> {
        self.cas.get_hex(key).map_err(|e| e.to_string())
    }

    /// `true` if a file for the key is present (not read or checked; cheap).
    pub fn has(&self, key: &str) -> bool {
        lp_cas::parse_key(key)
            .ok()
            .is_some_and(|k| matches!(self.cas.encoding(&k), Ok(Some(_))))
    }

    /// Reads every object and reports corrupt, unreadable, linked or stray files
    /// (`lp-server verify-store`).
    ///
    /// # Errors
    /// The store cannot be listed.
    pub fn fsck(&self) -> Result<lp_cas::FsckReport, String> {
        self.cas.fsck().map_err(|e| e.to_string())
    }
}
