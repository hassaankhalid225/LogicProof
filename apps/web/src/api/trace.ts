// Traceability graph of one safety function (FR-055; ADR-0039, ADR-0045). Shapes as in
// schemas/trace/logicproof.trace-1.schema.json ($defs/function: the server expands the stored
// logicproof.trace/2 tables into it) and services/api/DESIGN_NOTES.md API-18.
import { request } from "./client";

export type TraceRole = "input" | "logic" | "output";
export type TraceImpact = "affected" | "unknown" | "none";
export type TraceBasis = "change-path" | "widened-change-path" | "content-not-visible";
export type TraceElementKind =
  | "sensor"
  | "external-write"
  | "start-values"
  | "clock"
  | "undefined-values"
  | "f-block"
  | "standard-block"
  | "opaque-block"
  | "unknown-code"
  | "collapsed"
  | "actuator";

export type TraceNode = {
  id: string;
  kind: TraceElementKind | string;
  role: TraceRole | string;
  label: string;
  detail?: string;
  versions: string[];
  changes: string[];
  impact: TraceImpact | string;
  basis?: TraceBasis | string;
  on_path: boolean;
  unchanged_affected: boolean;
  declared: boolean;
  widened: boolean;
  members: string[];
};

export type TraceEdge = {
  from: string;
  to: string;
  kinds: string[];
  via: string[];
  via_total: number;
  call: boolean;
  versions: string[];
  impact: TraceImpact | string;
  basis?: TraceBasis | string;
  on_path: boolean;
};

export type TracePathStep = { node: string; lines: number[] };
export type TracePath = { version: string; steps: TracePathStep[]; hops: string[] };

export type FunctionTrace = {
  id: string;
  name: string;
  verdict: string;
  rule: string;
  reason: string;
  modes: Record<string, string>;
  nodes: TraceNode[];
  edges: TraceEdge[];
  path?: TracePath;
  unchanged_paths: { node: string; name: string; path: TracePath }[];
  notes: string[];
};

/** Counts per impact state. */
export type ImpactCounts = { affected: number; unknown: number; none: number };

/**
 * What the server's display cap left out of a large graph (ADR-0045). Evidence (the change
 * path, changed, affected, unchanged-but-affected and declared elements) is never left out.
 */
export type TraceTruncated = {
  node_limit: number;
  edge_limit: number;
  nodes_total: number;
  nodes_shown: number;
  edges_total: number;
  edges_shown: number;
  hidden_nodes: ImpactCounts;
  hidden_edges: ImpactCounts;
};

export type TraceResponse = {
  analysis_id: string;
  /** The stored form: logicproof.trace/2, or logicproof.trace/1 for older results. */
  schema: string;
  analysis_version: string;
  impact_hash: string;
  trace_hash: string;
  result_sha256: string;
  function: FunctionTrace;
  /** Present when the graph is shown in part. */
  truncated?: TraceTruncated;
};

const enc = encodeURIComponent;

/** `GET …/analyses/{aid}/trace/{sf}`. */
export function fetchTrace(pid: string, aid: string, sf: string): Promise<TraceResponse> {
  return request<TraceResponse>(
    "GET",
    `/api/v1/projects/${enc(pid)}/analyses/${enc(aid)}/trace/${enc(sf)}`,
  );
}

/**
 * Impact for display: anything unexpected counts as unknown, never as none (FR-035,
 * NFR-040).
 */
export function impactOf(v: string): TraceImpact {
  return v === "affected" || v === "none" ? v : "unknown";
}
