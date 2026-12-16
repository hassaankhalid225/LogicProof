import type { ReactNode } from "react";
import { useT } from "../i18n/useT";
import { Banner } from "./Banner";

export type Crumb = { label: ReactNode; href?: string };

/**
 * The page header pattern (ADR-0049): breadcrumb, the page title (`h2`; the product name is
 * the `h1`), its status, the page's actions and one sentence of introduction.
 */
export function PageHeader({
  crumbs,
  title,
  status,
  actions,
  intro,
}: {
  crumbs?: Crumb[];
  title: ReactNode;
  status?: ReactNode;
  actions?: ReactNode;
  intro?: ReactNode;
}) {
  const t = useT();
  return (
    <div className="lp-page-head">
      {crumbs !== undefined && crumbs.length > 0 && (
        <nav aria-label={t("breadcrumb-label")} className="lp-breadcrumb">
          <ol>
            {crumbs.map((c, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: the trail is positional
              <li key={i} aria-current={c.href === undefined ? "page" : undefined}>
                {c.href === undefined ? c.label : <a href={c.href}>{c.label}</a>}
              </li>
            ))}
          </ol>
        </nav>
      )}
      <div className="lp-page-head__row">
        <div className="lp-page-head__title">
          <h2>{title}</h2>
          {status}
        </div>
        {actions !== undefined && <div className="lp-page-head__actions">{actions}</div>}
      </div>
      {intro !== undefined && <p className="lp-prose lp-page-head__intro">{intro}</p>}
    </div>
  );
}

/** Placeholder rows while a page loads; the region is busy and says "Loading…" in words. */
export function Skeleton({ lines = 6 }: { lines?: number }) {
  const t = useT();
  return (
    <div className="lp-skeleton" aria-busy="true">
      <p className="lp-visually-hidden">{t("loading")}</p>
      {Array.from({ length: lines }, (_, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: decorative placeholders
        <div key={i} className="lp-skeleton__line" aria-hidden="true" />
      ))}
    </div>
  );
}

/** A failed load: what happened, and a button to try again. */
export function LoadError({ message, retry }: { message: string; retry?: () => void }) {
  const t = useT();
  return (
    <Banner kind="danger" title={t("load-failed")} live>
      <p>{message}</p>
      {retry !== undefined && (
        <p>
          <button type="button" className="lp-button" onClick={retry}>
            {t("retry")}
          </button>
        </p>
      )}
    </Banner>
  );
}
