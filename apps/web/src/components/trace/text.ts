// Shared wording of the traceability graph and its table (one source, so the table says
// exactly what the graph shows; NFR-060).
import { impactOf, type TraceEdge, type TraceImpact, type TraceNode } from "../../api/trace";
import type { Translate } from "../../i18n";

const KINDS = new Set([
  "sensor",
  "external-write",
  "start-values",
  "clock",
  "undefined-values",
  "f-block",
  "standard-block",
  "opaque-block",
  "unknown-code",
  "collapsed",
  "actuator",
]);
const FIXED_LABELS: Record<string, string> = {
  "external-writes-unknown": "trace-label-external-writes-unknown",
  "start-values": "trace-label-start-values",
  clock: "trace-label-clock",
  "undefined-values": "trace-label-undefined-values",
  "unknown-code": "trace-label-unknown-code",
};
const EDGE_KINDS = new Set(["D", "DO", "C", "P", "NS", "X", "E", "IO", "R"]);
const BASES = new Set(["change-path", "widened-change-path", "content-not-visible"]);

/** Glyphs of the impact states; decorative next to the text (DESIGN_SYSTEM §7.4). */
export const IMPACT_GLYPH: Record<TraceImpact, string> = {
  affected: "▲",
  unknown: "?",
  none: "○",
};

export function kindText(t: Translate, kind: string): string {
  return KINDS.has(kind) ? t(`trace-kind-${kind}`) : kind;
}

/** The visible name of an element (fixed elements and collapsed chains have no label). */
export function nodeName(t: Translate, n: TraceNode): string {
  if (n.kind === "collapsed") return t("trace-collapsed-label", { n: n.members.length });
  const fixed = FIXED_LABELS[n.id];
  if (n.label === "" && fixed !== undefined) return t(fixed);
  return n.label === "" ? kindText(t, n.kind) : n.label;
}

export function impactText(t: Translate, impact: string): string {
  return t(`trace-impact-${impactOf(impact)}`);
}

export function basisText(t: Translate, basis: string | undefined): string {
  if (basis === undefined) return "";
  return BASES.has(basis) ? t(`trace-basis-${basis}`) : basis;
}

export function columnText(t: Translate, role: string): string {
  return t(`trace-column-${role === "input" || role === "output" ? role : "logic"}`);
}

export function versionsText(t: Translate, versions: string[]): string {
  return versions.map((v) => (v === "old" || v === "new" ? t(`trace-version-${v}`) : v)).join(", ");
}

/** How a connection carries values: its dependence kinds, and "call" for a call. */
export function edgeHow(t: Translate, e: TraceEdge): string {
  const parts = e.kinds.map((k) => (EDGE_KINDS.has(k) ? t(`edge-${k}`) : k));
  if (e.call) parts.push(t("trace-call-long"));
  return parts.join("; ");
}

/** Step numbers (1-based) of the change path per node id. */
export function pathSteps(steps: { node: string }[] | undefined): Map<string, number[]> {
  const m = new Map<string, number[]>();
  (steps ?? []).forEach((s, i) => {
    const list = m.get(s.node) ?? [];
    list.push(i + 1);
    m.set(s.node, list);
  });
  return m;
}

/** Flags of an element as words (changed, on the path, unchanged · affected, …). */
export function nodeFlags(t: Translate, n: TraceNode, steps: number[] | undefined): string[] {
  const out: string[] = [];
  for (const s of steps ?? []) out.push(t("trace-on-path", { step: s }));
  if (n.changes.length > 0) out.push(t("trace-changed"));
  if (n.unchanged_affected) out.push(t("trace-unchanged-affected"));
  if (n.declared) out.push(t("trace-declared"));
  if (n.widened) out.push(t("trace-widened"));
  return out;
}

/**
 * The third line of a node: the impact in words (an unchanged block on a change path says
 * so), or "" for no impact. The glyph is decorative.
 */
export function impactLine(t: Translate, n: TraceNode): { glyph: string; text: string } {
  const i = impactOf(n.impact);
  if (n.unchanged_affected && i === "affected") {
    return { glyph: IMPACT_GLYPH.affected, text: t("trace-unchanged-affected") };
  }
  return i === "none"
    ? { glyph: "", text: "" }
    : { glyph: IMPACT_GLYPH[i], text: impactText(t, i) };
}

/**
 * The accessible name of a node in the graph: the visible lines in their order (WCAG 2.5.3
 * label in name), then the impact and the marks the drawing shows as symbols.
 */
export function nodeAria(t: Translate, n: TraceNode, steps: number[] | undefined): string {
  const line = impactLine(t, n).text;
  const impact = impactText(t, n.impact);
  const flags = nodeFlags(t, n, steps).filter((f) => f !== line);
  return [nodeName(t, n), kindText(t, n.kind), line, line === impact ? "" : impact, ...flags]
    .filter((s) => s !== "")
    .join(", ");
}
