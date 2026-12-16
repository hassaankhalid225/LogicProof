import { type FunctionTrace, impactOf } from "../../api/trace";
import { useT } from "../../i18n/useT";
import { Hash } from "../Badges";
import { TableWrap } from "../TableWrap";
import type { Layout } from "./layout";
import {
  basisText,
  columnText,
  edgeHow,
  IMPACT_GLYPH,
  impactText,
  kindText,
  nodeFlags,
  nodeName,
  versionsText,
} from "./text";

/** Impact as glyph + text (+ basis), the same words as the graph. */
function ImpactCell({ impact, basis }: { impact: string; basis?: string | undefined }) {
  const t = useT();
  const i = impactOf(impact);
  return (
    <td className={`lp-trace-cell--${i}`}>
      <span className={`lp-trace-tag lp-trace-tag--${i}`}>
        <span aria-hidden="true">{IMPACT_GLYPH[i]} </span>
        {impactText(t, i)}
      </span>
      {basis !== undefined && <p className="lp-muted">{basisText(t, basis)}</p>}
    </td>
  );
}

/**
 * The equivalent table view of a traceability graph (NFR-060): every element and every
 * connection of the graph, in the graph's column order, with the same impact words and marks.
 */
export function TraceTable({
  fn,
  layout,
  steps,
}: {
  fn: FunctionTrace;
  layout: Layout;
  steps: Map<string, number[]>;
}) {
  const t = useT();
  const name = (id: string) => {
    const p = layout.byId.get(id);
    return p === undefined ? id : nodeName(t, p.node);
  };
  return (
    <div className="lp-trace-tables">
      <TableWrap label={t("trace-table-nodes", { sf: fn.id })}>
        <table className="lp-table" data-testid="trace-node-table">
          <caption>{t("trace-table-nodes", { sf: fn.id })}</caption>
          <thead>
            <tr>
              <th scope="col">{t("trace-col-step")}</th>
              <th scope="col">{t("trace-col-element")}</th>
              <th scope="col">{t("trace-col-kind")}</th>
              <th scope="col">{t("trace-col-column")}</th>
              <th scope="col">{t("trace-col-impact")}</th>
              <th scope="col">{t("trace-col-notes")}</th>
            </tr>
          </thead>
          <tbody>
            {layout.nodes.map((p) => {
              const n = p.node;
              const st = steps.get(n.id);
              const flags = nodeFlags(t, n, undefined);
              return (
                <tr key={n.id} data-node-id={n.id}>
                  <td className="lp-num">{st?.join(", ") ?? ""}</td>
                  <th scope="row">
                    {n.changes.length > 0 && <span aria-hidden="true">~ </span>}
                    {nodeName(t, n)}
                    {n.detail !== undefined && (
                      <>
                        {" "}
                        <span className="lp-muted" lang="en">
                          ({n.detail})
                        </span>
                      </>
                    )}
                  </th>
                  <td>{kindText(t, n.kind)}</td>
                  <td>{columnText(t, n.role)}</td>
                  <ImpactCell impact={n.impact} basis={n.basis} />
                  <td>
                    {flags.join(", ")}
                    {flags.length > 0 && <br />}
                    <span className="lp-muted">
                      {t("trace-versions")}: {versionsText(t, n.versions)}
                    </span>
                    {n.members.length > 0 && (
                      <details>
                        <summary>
                          {t("trace-details-members")} ({n.members.length})
                        </summary>
                        <ul className="lp-list">
                          {n.members.map((m) => (
                            <li key={m}>
                              <code className="lp-code">{m}</code>
                            </li>
                          ))}
                        </ul>
                      </details>
                    )}
                    {n.changes.length > 0 && (
                      <p>
                        {t("trace-details-changes")}:{" "}
                        {n.changes.map((c) => (
                          <Hash key={c} value={c} />
                        ))}
                      </p>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </TableWrap>
      <TableWrap label={t("trace-table-edges", { sf: fn.id })}>
        <table className="lp-table" data-testid="trace-edge-table">
          <caption>{t("trace-table-edges", { sf: fn.id })}</caption>
          <thead>
            <tr>
              <th scope="col">{t("trace-col-from")}</th>
              <th scope="col">{t("trace-col-to")}</th>
              <th scope="col">{t("trace-col-how")}</th>
              <th scope="col">{t("trace-col-impact")}</th>
              <th scope="col">{t("trace-col-via")}</th>
            </tr>
          </thead>
          <tbody>
            {layout.edges.map((pe) => {
              const e = pe.edge;
              return (
                <tr key={`${e.from}→${e.to}`} data-edge={`${e.from}→${e.to}`}>
                  <th scope="row">{name(e.from)}</th>
                  <td>{name(e.to)}</td>
                  <td>
                    {edgeHow(t, e)}
                    {e.on_path && (
                      <>
                        <br />
                        <strong>{t("trace-path-heading")}</strong>
                      </>
                    )}
                  </td>
                  <ImpactCell impact={e.impact} basis={e.basis} />
                  <td>
                    {e.via.map((v) => (
                      <code key={v} className="lp-code lp-trace-via">
                        {v}
                      </code>
                    ))}
                    {e.via_total > e.via.length && (
                      <span> {t("trace-via-more", { n: e.via_total - e.via.length })}</span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </TableWrap>
    </div>
  );
}
