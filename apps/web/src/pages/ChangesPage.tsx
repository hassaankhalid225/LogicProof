// Rendered changes of an analysis (ADR-0035, FR-051): per changed element the old and new
// version side by side as an accessible SVG image, with the same content as a table. Marks
// are shape plus text in the drawing and text in the table, never colour alone. Keyboard:
// a native select chooses the change; the drawing region scrolls with the arrow keys when it
// is wider than the screen.
import { useLocalization } from "@fluent/react";
import { useEffect, useId, useState } from "react";
import { ApiError } from "../api/client";
import {
  type ChangeView,
  fetchViews,
  type RenderedView,
  type ReportLang,
  type ReportViews,
  reportUrl,
  svgDataUrl,
} from "../api/reports";
import { Banner } from "../components/Banner";
import { TableWrap } from "../components/TableWrap";
import { useErrorText, useT } from "../i18n/useT";
import { href } from "../router";

function useLang(): ReportLang {
  const { l10n } = useLocalization();
  const first = [...l10n.bundles][0];
  return first?.locales[0] === "de" ? "de" : "en";
}

/** One rendered view: the drawing and its table alternative. */
export function RenderedViewFigure({ view }: { view: RenderedView }) {
  const t = useT();
  const descId = useId();
  return (
    <figure className="lp-figure">
      <TableWrap label={view.title}>
        <img src={svgDataUrl(view.svg)} alt={view.title} aria-describedby={descId} />
      </TableWrap>
      <figcaption id={descId}>{view.desc}</figcaption>
      {view.note !== undefined && <p className="lp-note">{view.note}</p>}
      <TableWrap label={t("diff-page-table")}>
        <table className="lp-table">
          <caption>{t("diff-page-table")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("diff-page-col-side")}</th>
              <th scope="col">{t("diff-page-col-element")}</th>
              <th scope="col">{t("diff-page-col-kind")}</th>
              <th scope="col">{t("diff-page-col-detail")}</th>
              <th scope="col">{t("diff-page-col-mark")}</th>
            </tr>
          </thead>
          <tbody>
            {view.rows.map((r, i) => (
              // Rows have no identity of their own; their order is fixed by the renderer.
              // biome-ignore lint/suspicious/noArrayIndexKey: stable order from the server
              <tr key={i}>
                <td>
                  {r.side === undefined ? t("diff-page-side-both") : t(`render-side-${r.side}`)}
                </td>
                <td className="lp-code">{r.element}</td>
                <td>{r.kind}</td>
                <td className="lp-code">{r.detail}</td>
                <td>
                  {r.mark === "unchanged" ? (
                    t("render-mark-unchanged")
                  ) : (
                    <strong>{t(`render-mark-${r.mark}`)}</strong>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableWrap>
    </figure>
  );
}

function label(c: ChangeView): string {
  return c.categories.length === 0 ? c.element : `${c.element} (${c.categories.join(", ")})`;
}

export function ChangesPage({ pid, aid }: { pid: string; aid: string }) {
  const t = useT();
  const errorText = useErrorText();
  const lang = useLang();
  const [views, setViews] = useState<ReportViews | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState(0);
  const selectId = useId();

  useEffect(() => {
    let live = true;
    setError(null);
    fetchViews(pid, aid, lang)
      .then((v) => {
        if (live) setViews(v);
      })
      .catch((e: unknown) => {
        if (live)
          setError(e instanceof ApiError ? errorText(e.code) : errorText("server.internal"));
      });
    return () => {
      live = false;
    };
  }, [pid, aid, lang, errorText]);

  const breadcrumb = (
    <nav aria-label={t("breadcrumb-label")} className="lp-breadcrumb">
      <ol>
        <li>
          <a href={href({ name: "projects" })}>{t("projects-heading")}</a>
        </li>
        <li>
          <a href={href({ name: "project", pid })}>{pid}</a>
        </li>
        <li>
          <a href={href({ name: "analysis", pid, aid })}>{aid}</a>
        </li>
        <li aria-current="page">{t("diff-page-heading")}</li>
      </ol>
    </nav>
  );

  if (error !== null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1}>
        {breadcrumb}
        <h2>{t("diff-page-heading")}</h2>
        <Banner kind="danger" title={error} live />
      </main>
    );
  }
  if (views === null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1} aria-busy="true">
        {breadcrumb}
        <h2>{t("loading")}</h2>
      </main>
    );
  }
  const drawable = views.changes.filter((c) => c.view !== undefined);
  const current = drawable[Math.min(selected, Math.max(drawable.length - 1, 0))];
  return (
    <main className="lp-main lp-main--wide" id="main" tabIndex={-1}>
      {breadcrumb}
      <h2>{t("diff-page-heading")}</h2>
      <p className="lp-prose">{t("diff-page-intro")}</p>
      <p className="lp-note">{t("render-presentation-note")}</p>
      <p className="lp-note">{t("diff-page-server-note")}</p>

      <section className="lp-card" aria-labelledby="report-downloads">
        <h3 id="report-downloads">{t("diff-page-report")}</h3>
        <p className="lp-button-row">
          <a className="lp-button" href={reportUrl(pid, aid, "html", "en")} download>
            {t("diff-page-report-html-en")}
          </a>
          <a className="lp-button" href={reportUrl(pid, aid, "html", "de")} download>
            {t("diff-page-report-html-de")}
          </a>
          <a className="lp-button" href={reportUrl(pid, aid, "json", lang)} download>
            {t("diff-page-report-json")}
          </a>
          <a className="lp-button" href={reportUrl(pid, aid, "sarif", lang)} download>
            {t("diff-page-report-sarif")}
          </a>
        </p>
      </section>

      <section className="lp-card" aria-labelledby="rendered-changes">
        <h3 id="rendered-changes">{t("diff-page-select")}</h3>
        {current === undefined || current.view === undefined ? (
          <p className="lp-prose">{t("diff-page-none")}</p>
        ) : (
          <>
            <div className="lp-field">
              <label htmlFor={selectId}>{t("diff-page-select")}</label>
              <select
                id={selectId}
                value={Math.min(selected, drawable.length - 1)}
                onChange={(e) => setSelected(Number(e.target.value))}
              >
                {drawable.map((c, i) => (
                  <option key={c.id} value={i}>
                    {`${i + 1}. ${label(c)}`}
                  </option>
                ))}
              </select>
            </div>
            <RenderedViewFigure view={current.view} />
          </>
        )}
        {views.diagrams.map((d) => (
          <RenderedViewFigure key={`${d.unit}/${d.network}`} view={d.view} />
        ))}
      </section>
      <p className="lp-note">
        <a href={href({ name: "analysis", pid, aid })}>{t("diff-page-back")}</a>
      </p>
    </main>
  );
}
