import type { AnalysisSandbox } from "../api/types";
import { useT } from "../i18n/useT";
import { useFormatTime } from "./Time";

/**
 * The analyzer sandbox report stored with an analysis or its approval (Q-AZ-5), shown
 * compactly and honestly: what the analyzer process reports is self-attested (ADR-0033
 * decision 2, M8 security review F-17); whether it matches the server's own start-up probe
 * is the server's comparison.
 */
export function SandboxView({ sandbox }: { sandbox: AnalysisSandbox }) {
  const t = useT();
  const fmt = useFormatTime();
  const job = sandbox.job;
  return (
    <div className="lp-sandbox" data-testid="sandbox">
      <p className="lp-sandbox__line">
        <span aria-hidden="true">{job.enforced ? "✓ " : "! "}</span>
        {job.enforced
          ? t("sbx-enforced", { platform: job.platform, mode: job.mode })
          : t("sbx-degraded", {
              platform: job.platform,
              mode: job.mode,
              gaps: job.gaps.join("; "),
            })}
      </p>
      <p className="lp-note lp-sandbox__line">{t("sbx-self-attested")}</p>
      <p className={`lp-sandbox__line ${sandbox.matches_probe ? "lp-note" : "lp-field-error"}`}>
        {sandbox.matches_probe
          ? t("sbx-matches", { at: fmt(sandbox.server_probe_at) })
          : t("sbx-differs", { at: fmt(sandbox.server_probe_at) })}
      </p>
      {job.layers.length > 0 && (
        <details>
          <summary>{t("sbx-layers")}</summary>
          <ul className="lp-list">
            {job.layers.map((l) => (
              <li key={l.name}>
                <code className="lp-code">{t("sbx-layer", { name: l.name, state: l.state })}</code>
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}
