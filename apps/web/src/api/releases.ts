// Releases, recorded tests and serial numbers (ADR-0040; PRD J5, J6, FR-061..FR-069).
// Same origin only; the server builds and signs the evidence pack.
import { request } from "./client";

const base = "/api/v1";
const enc = encodeURIComponent;

export interface PersonOut {
  actor_id: string;
  display_name: string;
}

export type TestOutcome = "passed" | "failed" | "not-run";

export interface TestEntryOut {
  test_id: string;
  outcome: TestOutcome;
  reference: string;
  note: string;
}

export interface TestsOut {
  recorded_by: PersonOut;
  recorded_at: string;
  acceptance_confirmed: boolean;
  tests: TestEntryOut[];
}

export interface SuggestedTest {
  id: string;
  title: string;
}

export interface Candidate {
  analysis_id: string;
  title: string;
  approved: boolean;
  suggested_tests: SuggestedTest[];
  tests: TestsOut | null;
  released_in: string | null;
}

export interface SignatureOut {
  name: string;
  value: string;
  source: string;
  confirmed_by: PersonOut;
}

export interface ReleaseInfo {
  id: string;
  label: string;
  released_at: string;
  released_by: PersonOut;
  language: string;
  retention_years: number;
  retention_until: string;
  changes: { analysis_id: string; title: string }[];
  pack_id: string;
  manifest_sha256: string;
  serials: string[];
  signatures: SignatureOut[];
  archived_at: string | null;
}

export interface ReleasesView {
  releases: ReleaseInfo[];
  candidates: Candidate[];
  can_release: boolean;
  can_record_tests: boolean;
  default_retention_years: number;
}

export interface RecordTests {
  acceptance_confirmed: boolean;
  tests: { test_id: string; outcome: TestOutcome; reference: string; note: string }[];
}

export type IdentKind = "program" | "block" | "library" | "firmware";
export const IDENT_KINDS: readonly IdentKind[] = ["program", "block", "library", "firmware"];

export type ExportMethod = "user-export" | "agent" | "git-commit";
export const EXPORT_METHODS: readonly ExportMethod[] = ["user-export", "agent", "git-commit"];

/** Smallest retention the server accepts (FR-066). */
export const MIN_RETENTION_YEARS = 5;

export interface CreateRelease {
  label: string;
  manufacturer: string;
  machine_type: string;
  language: "en" | "de";
  export_method: ExportMethod;
  engineering_tool?: string;
  signatures: { name: string; value: string; source: string }[];
  identification: {
    name: string;
    kind: IdentKind;
    version: string;
    signature?: string;
    file?: string;
  }[];
  analyses: string[];
  retention_years?: number;
}

export interface Assignment {
  serial: string;
  release_id: string;
  release_label: string;
  date: string;
}

export interface AssignResult {
  assigned: string[];
  moved: Assignment[];
}

export interface TimelineEntry {
  seq: number;
  release_id: string;
  release_label: string;
  date: string;
  at: string;
  by: PersonOut;
  reason: string | null;
  current: boolean;
  moved_from: string | null;
}

export interface SerialView {
  serial: string;
  timeline: TimelineEntry[];
}

const project = (pid: string) => `${base}/projects/${enc(pid)}`;

export const releasesApi = {
  list: (pid: string) => request<ReleasesView>("GET", `${project(pid)}/releases`),
  create: (pid: string, body: CreateRelease) =>
    request<ReleaseInfo>("POST", `${project(pid)}/releases`, body),
  recordTests: (pid: string, aid: string, body: RecordTests) =>
    request<TestsOut>("PUT", `${project(pid)}/analyses/${enc(aid)}/tests`, body),
  assignSerials: (
    pid: string,
    rid: string,
    body: { serials: string; date: string; reason?: string },
  ) => request<AssignResult>("POST", `${project(pid)}/releases/${enc(rid)}/serials`, body),
  serials: (pid: string) => request<Assignment[]>("GET", `${project(pid)}/serials`),
  serial: (pid: string, serial: string) =>
    request<SerialView>("GET", `${project(pid)}/serials/${enc(serial)}`),
};

/** Download URL of a release's evidence pack (a plain link: GET needs no CSRF token). */
export function packUrl(pid: string, rid: string): string {
  return `${project(pid)}/releases/${enc(rid)}/pack`;
}
