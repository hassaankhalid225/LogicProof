// Hand-written mirror of services/api/crates/lp-api-types (first M7 slice). Generating this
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
}

export interface SessionInfo {
  user: UserInfo;
  csrf_token: string;
  idle_timeout_secs: number;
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
}

export interface CreateAnalysis {
  title: string;
  old_path: string;
  new_path: string;
  register_path: string;
  hints_path: string | null;
}

export interface AnalysisInputs {
  old_path: string;
  new_path: string;
  register_path: string;
  hints_path: string | null;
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

export interface ResultDoc {
  impact: ImpactDoc;
  impact_hash: string;
  revalidation: Revalidation;
  revalidation_hash: string;
  register_hash: string;
  old_project_sem: string;
  new_project_sem: string;
}
