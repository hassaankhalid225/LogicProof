// Hand-written mirror of services/api/crates/lp-api-types (M7, ADR-0034). Generating this
// file from an OpenAPI document is a follow-up (services/api/DESIGN_NOTES.md API-03).

export type Role =
  "viewer" | "author" | "safety-reviewer" | "safety-approver" | "release-manager" | "auditor";

export type Status = "draft" | "in-review" | "approved" | "rejected" | "needs-analysis";

export type Action = "submit" | "approve" | "reject" | "needs-analysis";

export interface UserInfo {
  actor_id: string;
  username: string;
  display_name: string;
  admin: boolean;
  /** Disabled accounts cannot sign in (M8 review F-11). */
  disabled?: boolean;
  /** The password in force was set by an administrator or the host operator, not the holder. */
  password_set_by_other?: boolean;
  /**
   * Two-admin rule (M8 re-check N-04): actor id of the administrator who asked for this account
   * to become an administrator; a second, independent administrator confirms. Absent: nothing
   * is pending.
   */
  admin_requested_by?: string | null;
  /** A single sign-on identity is linked to the account (ADR-0041). */
  sso_linked?: boolean;
  /** The account has a local password (absent on older servers: true). */
  has_password?: boolean;
}

/** How a session was authenticated (ADR-0041). */
export type AuthMethod = "password" | "sso";

export interface SessionInfo {
  user: UserInfo;
  csrf_token: string;
  idle_timeout_secs: number;
  /** The site runs the two-admin rule (ADR-0032 decision 6); absent on older servers. */
  two_admin_rule?: boolean;
  /** `sso` sessions re-authenticate for approvals at the identity provider. */
  auth_method?: AuthMethod;
  /** Site policy: unsent texts are deleted on sign-out (ADR-0052); absent on older servers. */
  clear_drafts_on_sign_out?: boolean;
}

/** `GET /api/v1/sso`. */
export interface SsoInfo {
  enabled: boolean;
  display_name?: string | null;
}

/** `GET /api/v1/session/reauth`. */
export interface ReauthStatus {
  fresh: boolean;
}

/** One single sign-on identity linked to the signed-in account (ADR-0056). */
export interface LinkedIdentity {
  issuer: string;
  subject: string;
  /** The configured provider's name when the issuer is the configured one. */
  provider?: string | null;
  linked_at: string;
  linked_by: "self" | "administrator" | "just-in-time";
}

/** `GET /api/v1/session/sso`. */
export interface LinkedIdentities {
  identities: LinkedIdentity[];
  has_password: boolean;
}

/** `DELETE /api/v1/session` of a single sign-on session (200). */
export interface LogoutInfo {
  idp_logout_url: string;
}

/** `GET /api/v1/sso/requests` (admin): a sign-in by an identity without an account. */
export interface SsoRequestInfo {
  id: string;
  issuer: string;
  subject: string;
  name_hint?: string | null;
  username_hint?: string | null;
  email_hint?: string | null;
  first_at: string;
  last_at: string;
  attempts: number;
}

/** `POST /api/v1/sso/requests/{id}/account`. */
export interface CreateSsoAccount {
  username: string;
  display_name: string;
}

export interface Person {
  actor_id: string;
  display_name: string;
}

export interface ProjectSummary {
  id: string;
  name: string;
  my_roles: Role[];
  analyses: number;
  in_review: number;
}

export interface Member {
  person: Person;
  username: string;
  roles: Role[];
}

export interface VerdictCounts {
  affected: number;
  not_affected: number;
  unknown: number;
}

export interface AnalysisSummary {
  id: string;
  project_id: string;
  title: string;
  status: Status;
  author: Person;
  created_at: string;
  counts: VerdictCounts;
  unresolved_calls: number;
}

export interface ProjectDetail {
  id: string;
  name: string;
  my_roles: Role[];
  members: Member[];
  analyses: AnalysisSummary[];
  can_create_analysis: boolean;
  input_root_label: string;
  /** Folder under the input root the project reads from (M8 review F-08). */
  input_folder?: string | null;
}

export interface CreateAnalysis {
  title: string;
  old_path: string;
  new_path: string;
  register_path: string;
  hints_path: string | null;
  vendor_compare_path?: string | null;
}

/** State of an analysis job (`POST …/analyses` answers 202 with a queued job). */
export type JobState = "queued" | "running" | "done" | "failed";

export interface JobError {
  code: string;
  detail: string;
}

export interface AnalysisJob {
  id: string;
  project_id: string;
  state: JobState;
  created_at: string;
  analysis_id: string | null;
  error: JobError | null;
}

export interface AnalysisInputs {
  old_path: string;
  new_path: string;
  register_path: string;
  hints_path: string | null;
  vendor_compare_path?: string | null;
  /** As bound into the record: the author's pseudonymous id (free text in older analyses). */
  vendor_compare_typed_by?: string | null;
  /** The account behind `vendor_compare_typed_by`, when it is one. */
  vendor_compare_typist?: Person | null;
  /** SHA-256 of the list file bound into the record (record-binding/2); absent on older analyses. */
  vendor_compare_sha256?: string | null;
  old_snapshot: string;
  new_snapshot: string;
  old_files: number;
  new_files: number;
  old_blocking: boolean;
  new_blocking: boolean;
}

export interface Allowed {
  allowed: boolean;
  reason: string | null;
}

export interface AnalysisActions {
  submit: Allowed;
  approve: Allowed;
  reject: Allowed;
  needs_analysis: Allowed;
  /** Record or change a finding's disposition (ADR-0034); absent on older servers. */
  disposition?: Allowed;
  /** Comment on a finding (FR-056); absent on older servers. */
  comment?: Allowed;
}

export interface PolicyInfo {
  id: string;
  version: number;
  approver_role: Role;
  reviewer_roles: Role[];
  author_may_decide: boolean;
  reauthentication: boolean;
  min_reason_chars: number;
  /**
   * Q-34-2 (ADR-0034 addendum): when `false` (the default), an approver who recorded or last
   * changed the disposition of a blocking finding may not approve (`four-eyes.disposition`).
   * Absent on older servers.
   */
  approver_may_disposition?: boolean;
}

export interface HistoryEntry {
  at: string;
  actor: Person;
  action: string;
  role: Role | null;
  status: Status;
  reason: string | null;
  audit_seq: number;
}

export interface ApprovalInfo {
  approver: Person;
  role: Role;
  at: string;
  reason: string;
  record_hash: string;
  record_sha256: string;
  key_id: string;
  policy: string;
  /** SHA-256 of the signed approval statement (approval/v1); absent on older approvals. */
  approval_sha256?: string | null;
  /** Who set up the author's and the approver's account (M8 review F-05); absent on older approvals. */
  author_account?: AccountHistory | null;
  approver_account?: AccountHistory | null;
  /** The sandbox of the re-run at approval time (Q-AZ-5); absent on older approvals. */
  sandbox?: AnalysisSandbox | null;
  /** Version of the signed approval statement (3 binds the dispositions, ADR-0034). */
  statement_version?: number | null;
  /** SHA-256 of the disposition list the approval binds (`logicproof.dispositions/1`). */
  dispositions_sha256?: string | null;
  /** Set when a later change withdrew the approval (FR-054). */
  invalidated?: Invalidation | null;
}

/** Why an approval no longer stands (FR-054). */
export interface Invalidation {
  at: string;
  by: Person;
  /** What changed: `disposition`, or `rule-set` (the server runs another rule set, ADR-0038). */
  change: string;
  finding_id?: string | null;
  audit_seq: number;
}

/** Where a finding that needs a disposition comes from (ADR-0034). */
export type FindingSource = "reconciliation" | "verdict" | "rule";

/** Disposition of a finding (ADR-0034). */
export type DispositionKind = "confirmed" | "not-relevant" | "product-defect";

export interface DispositionInfo {
  kind: DispositionKind;
  /** As entered (empty where none is required). */
  justification: string;
  by: Person;
  role: Role | null;
  at: string;
  audit_seq: number;
}

/** A comment on a finding (FR-056): plain text, shown as text. */
export interface CommentInfo {
  by: Person;
  at: string;
  text: string;
  mentions: Person[];
  audit_seq: number;
}

/** A finding of the analysis that needs a disposition. */
export interface FindingInfo {
  /** `f-` + SHA-256 hex of the finding's canonical content. */
  id: string;
  source: FindingSource;
  /** `R1`..`R4` for reconciliation findings; the verdict for verdict findings. */
  kind: string;
  subject: string;
  /** Engine text (English). */
  text: string;
  /** Candidate explanations (RC-05): offered, never applied automatically. */
  candidates: string[];
  blocking: boolean;
  allowed: DispositionKind[];
  justification_required: DispositionKind[];
  disposition: DispositionInfo | null;
  comments: CommentInfo[];
  /** For a rule finding: its id in the rule report (`RF-` + 16 hex digits, ADR-0038). */
  rule_finding_id?: string | null;
}

/** "N of M findings dispositioned". */
export interface FindingsStatus {
  total: number;
  blocking: number;
  dispositioned: number;
  open_blocking: string[];
  /** What an approval now would bind; sent back with the approval. */
  dispositions_sha256: string;
}

export interface DispositionRequest {
  kind: DispositionKind;
  justification?: string;
}

export type NotificationKind = "mention";

/** An in-app notification (no e-mail). */
export interface Notification {
  id: number;
  kind: NotificationKind;
  at: string;
  by: Person;
  project_id: string;
  analysis_id: string;
  finding_id: string | null;
  /** Plain text, at most 200 characters. */
  excerpt: string;
  read: boolean;
}

export interface NotificationList {
  unread: number;
  items: Notification[];
}

/** One layer of the analyzer's operating-system sandbox. */
export interface SandboxLayerState {
  name: string;
  /** `enforced`, `partial`, `unavailable`, `failed` or `not-implemented`. */
  state: string;
}

export interface SandboxState {
  platform: string;
  /** `required` or `best-effort`. */
  mode: string;
  enforced: boolean;
  layers: SandboxLayerState[];
  gaps: string[];
  kernel?: string | null;
  landlock_abi?: number | null;
}

/** The sandbox an analysis ran in (Q-AZ-5). `job` is self-attested by the analyzer. */
export interface AnalysisSandbox {
  job: SandboxState;
  server_probe: SandboxState;
  server_probe_at: string;
  matches_probe: boolean;
  self_attested: boolean;
}

/** Who created an account, set its password and granted its project roles (null: not recorded). */
export interface AccountHistory {
  created_by: Person | null;
  password_set_by: Person | null;
  roles_granted_by: Person | null;
  /**
   * Every administrator who controls the account through the chain of password settings (and,
   * under the two-admin rule, creations and role grants) (ADR-0032 decision 6). Empty or
   * absent: none recorded.
   */
  controlled_by?: Person[];
}

export interface AnalysisDetail {
  summary: AnalysisSummary;
  inputs: AnalysisInputs;
  result: ResultDoc;
  result_sha256: string;
  record_hash: string;
  history: HistoryEntry[];
  actions: AnalysisActions;
  policy: PolicyInfo;
  approval: ApprovalInfo | null;
  /** The sandbox the analysis ran in; absent for older analyses and servers. */
  sandbox?: AnalysisSandbox | null;
  /** Findings that need a disposition (ADR-0034); absent on older servers. */
  findings?: FindingInfo[];
  findings_status?: FindingsStatus | null;
  /** Approvals withdrawn by a later change (FR-054), oldest first. */
  superseded_approvals?: ApprovalInfo[];
  /** The safety rule set the analysis ran (ADR-0038); absent when the rule checks did not run. */
  rule_set?: RuleSetInfo | null;
}

/** A safety rule set as an analysis ran it (ADR-0038). */
export interface RuleSetInfo {
  id: string;
  version: string;
  content_hash: string;
  /** The server runs this rule set now; when `false` the analysis cannot be approved. */
  current: boolean;
}

export interface DecisionRequest {
  action: Action;
  reason?: string;
  password?: string;
  statement_confirmed?: boolean;
  /** The disposition list the approver saw (`FindingsStatus.dispositions_sha256`). */
  dispositions_sha256?: string;
}

export interface CreateUser {
  username: string;
  display_name: string;
  password: string;
  admin: boolean;
}

export interface StatusCounts {
  draft: number;
  in_review: number;
  approved: number;
  rejected: number;
  needs_analysis: number;
}

export interface FlaggedVerdict {
  analysis: AnalysisSummary;
  function_id: string;
  function_name: string;
  verdict: Verdict;
}

export interface ProjectDashboard {
  id: string;
  name: string;
  my_roles: Role[];
  can_read: boolean;
  status_counts: StatusCounts;
  waiting_for_me: AnalysisSummary[];
  recent_flags: FlaggedVerdict[];
}

export interface Dashboard {
  projects: ProjectDashboard[];
}

export interface KeyInfo {
  key_id: string;
  public_key_pem: string;
}

export interface Problem {
  type: string;
  title: string;
  status: number;
  code: string;
  detail: string;
  violations?: string[];
  /** For `disposition.missing`: the blocking findings without a disposition. */
  findings?: string[];
}

// ---------------------------------------------------------------- analysis result document
// The canonical JSON of `logicproof impact --json --revalidation` (lp-impact, lp-diff).

export type Verdict = "affected" | "not affected" | "unknown";

export interface EvidencePath {
  version: string;
  hops: string[];
}

export interface Contributor {
  kind: string;
  reason: string;
  unit: string;
  unit_name: string;
  network: number;
  op: number;
  location: string;
  source?: string[];
  writes_top: boolean;
  /** Element locations reached through the op's own variable-index access of `location`
   * (`lp-analysis/8`, ADR-0061); absent on every other contributor. */
  elements?: string[];
}

export interface Incompleteness {
  top: boolean;
  counts?: Record<string, number>;
  contributors: Contributor[];
}

export interface FunctionResult {
  id: string;
  name: string;
  verdict: Verdict;
  qualifiers: string[];
  rule: string;
  reason: string;
  changes: string[];
  path?: EvidencePath;
  modes: Record<string, string>;
  inputs_added: string[];
  inputs_removed: string[];
  notes: string[];
  incompleteness?: Record<string, Incompleteness>;
}

export interface DiffElement {
  k: string;
  name?: string;
  net?: number;
  op?: number;
  op_kind?: string;
  member?: string;
  unit?: string;
}

export interface DiffEdit {
  at: string;
  category: string;
  old?: string;
  new?: string;
}

export interface DiffChange {
  id: string;
  /** `false` for informational records (rename only, a move that changes no order). */
  semantic?: boolean;
  categories: string[];
  tags: string[];
  edits: DiffEdit[];
  element_old?: DiffElement;
  element_new?: DiffElement;
  value_old?: string;
  value_new?: string;
  source_old: string[];
  source_new: string[];
}

export interface UnchangedAffected {
  unit: string;
  name: string;
  f_unit: boolean;
  functions: string[];
  path?: EvidencePath;
}

export interface NotCalled {
  change: string;
  element: string;
  not_called_in: Record<string, string[]>;
}

export interface ImpactDoc {
  schema: string;
  analysis_version: string;
  mode: string;
  diff: {
    changes: DiffChange[];
    summary: {
      changes: number;
      informational: number;
      units_changed: number;
      units_unchanged: number;
    };
  };
  diff_hash: string;
  functions: FunctionResult[];
  not_analysed: string[];
  unchanged_affected: UnchangedAffected[];
  reached_no_output: string[];
  incomplete: { unresolved_calls: number; calls: { call: string; versions: string[] }[] };
  unmapped_seeds: string[];
  not_called: NotCalled[];
  summary: Record<string, number>;
  /** The safety rule checks (`logicproof.rules/1`, lp-rules), when they ran (ADR-0038). */
  rules?: RuleReport;
}

/** Check status of one rule: `checked`, `partial` or `not-checked` (RULES.md §1.3). */
export type RuleStatus = "checked" | "partial" | "not-checked";

export interface RuleResult {
  id: string;
  version: number;
  name: string;
  /** Anything but the three known values is shown as recorded, never as checked. */
  status: RuleStatus | string;
  /** Why the rule is partial or not checked (engine text, English). */
  reason: string;
  not_checked: string[];
}

export interface RuleFindingOp {
  unit: string;
  unit_name: string;
  network: number;
  op: number;
}

/** One rule finding (needs a disposition before approval, FR-041). */
export interface RuleFinding {
  id: string;
  source: "rule";
  rule: string;
  rule_version: number;
  severity: "high" | "medium" | "low" | string;
  blocking: boolean;
  function?: string;
  location: string;
  op?: RuleFindingOp;
  source_refs: string[];
  change?: string;
  path?: { hops: string[]; widened: boolean };
  /** Rule-specific facts (`writable`, `matched`, `written`, `old`, `new`). */
  evidence: Record<string, string>;
  /** Engine text (English, as hashed). */
  message: string;
}

export interface RuleReport {
  schema: string;
  rule_set: { id: string; version: string; content_hash: string };
  rules: RuleResult[];
  findings: RuleFinding[];
  summary: { findings: number; blocking: number; rules_not_fully_checked: number };
}

export interface TestReason {
  rule: string;
  function?: string;
  text: string;
}

export interface RevalidationTest {
  id: string;
  title?: string;
  functions: string[];
  suggested: boolean;
  rule: string;
  reasons: TestReason[];
}

export interface Revalidation {
  schema: string;
  tests: RevalidationTest[];
  items: { rule: string; subject: string; text: string; functions: string[]; changes: string[] }[];
  flags: { rule: string; function: string; text: string }[];
  summary: { suggested: number; not_suggested: number; items: number; flags: number };
}

/** One block of the typed vendor-compare list (`logicproof.vendor-compare/1`). */
export interface VendorEntry {
  name: string;
  number?: number;
  note?: string;
}

/** The typed list as the reconciliation echoes it (not a vendor format). */
export interface VendorCompareInput {
  schema: string;
  source?: string;
  filter: string;
  changed: VendorEntry[];
  collective_signature_old?: string;
  collective_signature_new?: string;
}

/** R1: vendor only; R2: LogicProof only; R3: no one-to-one match; R4: collective signatures. */
export type ReconKind = "R1" | "R2" | "R3" | "R4";

export interface ReconFinding {
  kind: string;
  subject: string;
  text: string;
  candidates: string[];
  blocking: boolean;
}

/** `logicproof.reconciliation/1` (lp-impact reconcile, ANALYSIS_SPEC §i). */
export interface Reconciliation {
  schema: string;
  analysis_version: string;
  input: VendorCompareInput;
  input_hash: string;
  /** Listed and seen as changed within the compare scope: name → LogicProof's reasons. */
  matched: Record<string, string[]>;
  /** Content not visible and named by the list: unchanged status not established. */
  invisible_named: string[];
  /** Content not visible, in scope and not named: unchanged status from the list (V4); SIK → source. */
  established_unchanged: Record<string, string>;
  findings: ReconFinding[];
  notes: string[];
}

export interface ResultDoc {
  impact: ImpactDoc;
  impact_hash: string;
  revalidation: Revalidation;
  revalidation_hash: string;
  register_hash: string;
  old_project_sem: string;
  new_project_sem: string;
  /** Present when the analysis used a typed vendor-compare list. */
  vendor_compare?: Reconciliation;
  vendor_compare_hash?: string;
}

export interface UpdateUser {
  disabled?: boolean;
  admin?: boolean;
}

export interface ChangePassword {
  current_password: string;
  new_password: string;
}
