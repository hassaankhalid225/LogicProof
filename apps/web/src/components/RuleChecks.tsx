import { useLocalization } from "@fluent/react";
import { Fragment } from "react";
import type { AnalysisDetail, FindingInfo, RuleFinding, RuleReport } from "../api/types";
import { useT } from "../i18n/useT";
import { Banner } from "./Banner";
import { EvidencePathView } from "./EvidencePath";
import { TableWrap } from "./TableWrap";

/**
 * Safety rule checks in review (ADR-0038). Titles, statuses and messages are rendered from the
 * rule id and the finding's parameters (`rules.ftl`) after hashing; the engine's English text,
 * which is what the analysis hashed, stays next to them. Every status and severity is glyph
 * plus text, never colour alone (WCAG 1.4.1), and a rule that was not fully checked is always
 * listed, so "not checked" is never hidden.
 */

const STATUS: Record<string, { glyph: string; id: string }> = {
  checked: { glyph: "✓", id: "rule-status-checked" },
  partial: { glyph: "◐", id: "rule-status-partial" },
  "not-checked": { glyph: "✗", id: "rule-status-not-checked" },
};

const SEVERITY: Record<string, { glyph: string; id: string }> = {
  high: { glyph: "▲", id: "rule-severity-high" },
  medium: { glyph: "◆", id: "rule-severity-medium" },
  low: { glyph: "▽", id: "rule-severity-low" },
};

/** Which parameters the localized message of each rule uses (rules.ftl). */
const MESSAGE_PARAMS: Record<string, ("function" | "unit")[]> = {
  "RC-01": ["function"],
  "RC-02": ["function", "unit"],
  "RC-03": ["unit"],
  "RC-04": ["function"],
};

/** `has(id)`: the message exists in the current bundle chain. */
function useHas(): (id: string) => boolean {
  const { l10n } = useLocalization();
  return (id: string) => l10n.getBundle(id) !== null;
}

/** The localized title of a rule; an unknown rule keeps its id. */
export function useRuleTitle(): (rule: string) => string {
  const t = useT();
  const has = useHas();
  return (rule: string) =>
    has(`rule-${rule}-title`) ? t(`rule-${rule}-title`) : t("rule-unknown-title", { rule });
}

/** The localized message of a rule finding, or `null` when a parameter is missing. */
export function useRuleMessage(): (f: RuleFinding) => string | null {
  const t = useT();
  const has = useHas();
  return (f: RuleFinding) => {
    const params = MESSAGE_PARAMS[f.rule];
    const id = `rule-${f.rule}-message`;
    if (params === undefined || !has(id)) return null;
    const args: Record<string, string> = { location: f.location };
    if (f.function !== undefined) args.function = f.function;
    if (f.op !== undefined) args.unit = f.op.unit_name;
    if (params.some((p) => args[p] === undefined)) return null;
    return t(id, args);
  };
}

export function RuleStatus({ status }: { status: string }) {
  const t = useT();
  const s = STATUS[status];
  // Anything but the three known statuses is shown as recorded, never as checked.
  if (s === undefined) {
    return (
      <span className="lp-rule-status">
        <span aria-hidden="true">? </span>
        <code className="lp-code">{status}</code>
      </span>
    );
  }
  return (
    <span className={`lp-rule-status lp-rule-status--${status}`}>
      <span aria-hidden="true">{s.glyph} </span>
      {t(s.id)}
    </span>
  );
}

export function Severity({ severity }: { severity: string }) {
  const t = useT();
  const s = SEVERITY[severity];
  if (s === undefined) return <code className="lp-code">{severity}</code>;
  return (
    <span className={`lp-severity lp-severity--${severity}`}>
      <span aria-hidden="true">{s.glyph} </span>
      {t(s.id)}
    </span>
  );
}

/** The rule report of an analysis, if the rule checks ran. */
export function ruleReport(detail: AnalysisDetail): RuleReport | undefined {
  return detail.result.impact.rules;
}

/**
 * Per-rule check status (table) with the rule set and whether the server still runs it. Shown
 * in the findings section.
 */
export function RuleChecksStatus({ detail }: { detail: AnalysisDetail }) {
  const t = useT();
  const title = useRuleTitle();
  const report = ruleReport(detail);
  // Older servers send neither the rule set nor rule findings: nothing to say.
  if (detail.rule_set === undefined && report === undefined) return null;
  if (report === undefined) {
    return (
      <div className="lp-rules" data-testid="rule-checks">
        <h4>{t("rules-heading")}</h4>
        <p className="lp-prose">
          <span aria-hidden="true">! </span>
          {t("rules-not-run")}
        </p>
      </div>
    );
  }
  const notFull = report.rules.filter((r) => r.status !== "checked").length;
  const count = (id: string) => report.findings.filter((f) => f.rule === id).length;
  const caption = t("rules-caption", {
    id: report.rule_set.id,
    version: report.rule_set.version,
  });
  return (
    <div className="lp-rules" data-testid="rule-checks">
      <h4>{t("rules-heading")}</h4>
      <p className="lp-prose">{t("rules-intro")}</p>
      {detail.rule_set !== undefined && detail.rule_set !== null && !detail.rule_set.current && (
        <Banner kind="warning" title={t("rules-set-changed")} />
      )}
      {notFull > 0 && (
        <p className="lp-prose">
          <strong>
            <span aria-hidden="true">! </span>
            {t("rules-not-full", { n: notFull })}
          </strong>
        </p>
      )}
      <TableWrap label={caption}>
        <table className="lp-table">
          <caption>{caption}</caption>
          <thead>
            <tr>
              <th scope="col">{t("rules-col-rule")}</th>
              <th scope="col">{t("rules-col-status")}</th>
              <th scope="col">{t("rules-col-findings")}</th>
              <th scope="col">{t("rules-col-reason")}</th>
            </tr>
          </thead>
          <tbody>
            {report.rules.map((r) => (
              <tr key={r.id}>
                <th scope="row">
                  <code className="lp-code">{r.id}</code> {title(r.id)}
                </th>
                <td>
                  <RuleStatus status={r.status} />
                </td>
                <td>{count(r.id)}</td>
                <td>
                  {r.reason !== "" && <span lang="en">{r.reason}</span>}
                  {r.not_checked.length > 0 && (
                    <>
                      <span className="lp-note lp-block">{t("rules-not-checked-list")}</span>
                      <ul className="lp-list" lang="en">
                        {r.not_checked.map((x) => (
                          <li key={x}>
                            <code className="lp-code">{x}</code>
                          </li>
                        ))}
                      </ul>
                    </>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableWrap>
      <p className="lp-note">
        {t("rules-set-hash")}{" "}
        <code className="lp-code lp-hash">{report.rule_set.content_hash}</code>
      </p>
    </div>
  );
}

/** What a rule finding flags: rule, severity, location, message, evidence and path. */
export function RuleFindingDetails({ f, detail }: { f: FindingInfo; detail: AnalysisDetail }) {
  const t = useT();
  const has = useHas();
  const title = useRuleTitle();
  const message = useRuleMessage();
  const rf = ruleReport(detail)?.findings.find((x) => x.id === f.rule_finding_id);
  if (rf === undefined) {
    return <p className="lp-note">{t("rule-finding-missing")}</p>;
  }
  const localized = message(rf);
  const evidence = Object.entries(rf.evidence).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
  return (
    <div className="lp-rule-finding">
      <p className="lp-rule-finding__title">
        <strong>{title(rf.rule)}</strong>
      </p>
      {localized !== null && <p className="lp-prose">{localized}</p>}
      <dl className="lp-values">
        <dt>{t("rule-severity")}</dt>
        <dd>
          <Severity severity={rf.severity} />
        </dd>
        {rf.function !== undefined && (
          <>
            <dt>{t("rule-function")}</dt>
            <dd>
              <code className="lp-code">{rf.function}</code>
            </dd>
          </>
        )}
        <dt>{t("rule-location")}</dt>
        <dd>
          <code className="lp-code">{rf.location}</code>
        </dd>
        {rf.op !== undefined && (
          <>
            <dt>{t("rule-block")}</dt>
            <dd>
              <code className="lp-code">{rf.op.unit_name}</code>{" "}
              <span className="lp-note">
                {t("rule-op", { network: rf.op.network, op: rf.op.op })}
              </span>
            </dd>
          </>
        )}
        {rf.source_refs.length > 0 && (
          <>
            <dt>{t("rule-source")}</dt>
            <dd>
              <ul className="lp-list">
                {rf.source_refs.map((s) => (
                  <li key={s}>
                    <code className="lp-code">{s}</code>
                  </li>
                ))}
              </ul>
            </dd>
          </>
        )}
        {evidence.map(([k, v]) => (
          <Fragment key={k}>
            <dt>{has(`rule-evidence-${k}`) ? t(`rule-evidence-${k}`) : k}</dt>
            <dd>
              <code className="lp-code" lang="en">
                {v}
              </code>
            </dd>
          </Fragment>
        ))}
        <dt>{t("rule-engine-message")}</dt>
        <dd lang="en">{rf.message}</dd>
        <dt>{t("rule-finding-id")}</dt>
        <dd>
          <code className="lp-code">{rf.id}</code>
        </dd>
      </dl>
      {rf.path !== undefined && rf.path.hops.length > 0 && (
        <>
          <EvidencePathView
            path={{ version: "new", hops: rf.path.hops }}
            label={t("rule-path-label", { location: rf.location })}
          />
          {rf.path.widened && (
            <p className="lp-prose">
              <span aria-hidden="true">! </span>
              {t("rule-path-widened")}
            </p>
          )}
        </>
      )}
    </div>
  );
}
