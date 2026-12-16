import type { EvidencePath as Path } from "../api/types";
import { useT } from "../i18n/useT";

const EDGE = /^\s*--([A-Z]+)-->\s*(.*)$/;
const KNOWN_EDGES = new Set(["D", "DO", "C", "P", "NS", "X", "E", "IO", "R"]);

/** One hop: the edge it was reached by (ANALYSIS_SPEC §b.2 kinds) and the node. */
export function parseHop(hop: string): { edge: string | null; node: string } {
  const m = EDGE.exec(hop);
  if (m === null) return { edge: null, node: hop.trim() };
  return { edge: m[1] ?? null, node: (m[2] ?? "").trim() };
}

/** Evidence-path breadcrumb (DESIGN_SYSTEM §7.5): ordered hops with hop-type chips. */
export function EvidencePathView({ path, label }: { path: Path; label: string }) {
  const t = useT();
  return (
    <nav className="lp-path" aria-label={label}>
      <p className="lp-path__version">{t("path-version", { version: path.version })}</p>
      <ol>
        {path.hops.map((hop, i) => {
          const { edge, node } = parseHop(hop);
          return (
            // biome-ignore lint/suspicious/noArrayIndexKey: hops are positional
            <li key={i}>
              {edge !== null && (
                <span className="lp-chip lp-chip--edge">
                  <span aria-hidden="true">→ </span>
                  {KNOWN_EDGES.has(edge) ? t(`edge-${edge}`) : edge}
                </span>
              )}
              <code className="lp-code">{node}</code>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
