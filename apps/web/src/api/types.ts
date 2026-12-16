// Hand-written mirror of services/api/crates/lp-api-types (M7). Generating this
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
}

export interface SessionInfo {
  user: UserInfo;
  csrf_token: string;
  idle_timeout_secs: number;
  /** The site runs the two-admin rule (ADR-0032 decision 6); absent on older servers. */
  two_admin_rule?: boolean;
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
}

export interface PolicyInfo {
  id: string;
  version: number;
  approver_role: Role;
  reviewer_roles: Role[];
  author_may_decide: boolean;
  reauthentication: boolean;
  min_reason_chars: number;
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
}

export interface DecisionRequest {
  action: Action;
  reason?: string;
  password?: string;
  statement_confirmed?: boolean;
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
