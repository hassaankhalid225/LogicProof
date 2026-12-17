import { type ReactNode, useId } from "react";
import { StatusBadge, VerdictBadge } from "../components/Badges";
import { PageHeader } from "../components/PageHeader";
import { useT } from "../i18n/useT";
import { href } from "../router";
import { SignInHelp } from "./LoginPage";

type Term = { term: ReactNode; text: string; extra?: string };

function Glossary({
  id,
  title,
  intro,
  terms,
}: {
  id: string;
  title: string;
  intro?: string;
  terms: Term[];
}) {
  return (
    <section className="lp-card" aria-labelledby={id}>
      <h3 id={id}>{title}</h3>
      {intro !== undefined && <p className="lp-prose">{intro}</p>}
      <dl className="lp-glossary">
        {terms.map((x, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed list
          <div key={i}>
            <dt>{x.term}</dt>
            <dd>
              {x.text}
              {x.extra !== undefined && <span className="lp-note lp-block">{x.extra}</span>}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

/**
 * Help and glossary (ADR-0049): the terms of the review in plain words. LogicProof flags and
 * suggests; the people named in the record decide.
 */
export function HelpPage({
  onShortcuts,
  signedOut = false,
}: {
  onShortcuts: () => void;
  /** Shown from the sign-in page's footer (ADR-0052): same help, plus the way back. */
  signedOut?: boolean;
}) {
  const t = useT();
  const id = useId();
  const statuses = ["draft", "in-review", "needs-analysis", "approved", "rejected"] as const;
  return (
    <main className="lp-main" id="main" tabIndex={-1}>
      <PageHeader
        title={t("help-heading")}
        intro={t("help-intro")}
        actions={
          signedOut ? (
            <a className="lp-button lp-button--primary" href={href({ name: "dashboard" })}>
              {t("help-back-to-sign-in")}
            </a>
          ) : undefined
        }
      />
      {signedOut && (
        <section className="lp-card" aria-labelledby={`${id}-signin`}>
          <h3 id={`${id}-signin`}>{t("login-help-heading")}</h3>
          <SignInHelp />
        </section>
      )}
      <Glossary
        id={`${id}-verdicts`}
        title={t("help-verdicts-heading")}
        intro={t("help-verdicts-intro")}
        terms={[
          { term: <VerdictBadge verdict="unknown" />, text: t("help-verdict-unknown") },
          { term: <VerdictBadge verdict="affected" />, text: t("help-verdict-affected") },
          { term: <VerdictBadge verdict="not affected" />, text: t("help-verdict-not-affected") },
        ]}
      />
      <Glossary
        id={`${id}-rules`}
        title={t("help-rules-heading")}
        intro={t("help-rules-intro")}
        terms={(["V1", "V2", "V3", "V4", "V5"] as const).map((r) => ({
          term: <span className="lp-chip lp-chip--rule">{r}</span>,
          text: t(`rule-${r}`),
        }))}
      />
      <Glossary
        id={`${id}-qual`}
        title={t("help-qualifiers-heading")}
        terms={(["restart-only", "timing", "context-merged", "coarse"] as const).map((q) => ({
          term: <span className="lp-chip lp-chip--qualifier">{t(`qualifier-${q}`)}</span>,
          text: t(`help-qualifier-${q}`),
        }))}
      />
      <Glossary
        id={`${id}-disp`}
        title={t("help-dispositions-heading")}
        intro={t("help-dispositions-intro")}
        terms={[
          { term: t("disp-kind-confirmed"), text: t("disp-help-confirmed") },
          { term: t("disp-kind-rule-confirmed"), text: t("disp-help-rule-confirmed") },
          { term: t("disp-kind-not-relevant"), text: t("disp-help-not-relevant") },
          { term: t("disp-kind-product-defect"), text: t("disp-help-product-defect") },
        ]}
      />
      <Glossary
        id={`${id}-status`}
        title={t("help-status-heading")}
        terms={statuses.map((s) => ({
          term: <StatusBadge status={s} />,
          text: t(`help-status-${s}`),
        }))}
      />
      <Glossary
        id={`${id}-review`}
        title={t("help-review-heading")}
        terms={[
          { term: t("help-four-eyes"), text: t("help-four-eyes-text") },
          { term: t("help-evidence-path"), text: t("help-evidence-path-text") },
          { term: t("help-unchanged-affected"), text: t("ua-intro") },
          { term: t("help-reconciliation"), text: t("recon-intro") },
          { term: t("help-record"), text: t("help-record-text") },
          { term: t("help-hash"), text: t("help-hash-text") },
          { term: t("help-stale"), text: t("help-stale-text") },
        ]}
      />
      <section className="lp-card" aria-labelledby={`${id}-keys`}>
        <h3 id={`${id}-keys`}>{t("kbd-heading")}</h3>
        <p className="lp-prose">{t("help-keys-intro")}</p>
        <p>
          <button type="button" className="lp-button" onClick={onShortcuts}>
            {t("kbd-open")}
          </button>
        </p>
      </section>
    </main>
  );
}
