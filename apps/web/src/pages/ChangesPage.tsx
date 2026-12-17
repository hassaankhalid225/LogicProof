// Rendered changes of an analysis (ADR-0035, FR-051): per changed element the old and new
// version side by side as an accessible SVG image, with the same content as a table. Marks
// are shape plus text in the drawing and text in the table, never colour alone. Keyboard:
// a native select chooses the change; the drawing region scrolls with the arrow keys when it
// is wider than the screen.
import { useLocalization } from "@fluent/react";
import { useCallback, useEffect, useId, useMemo, useState } from "react";
import { ApiError } from "../api/client";
import {
  type ChangeView,
  fetchViews,
  type RenderedView,
  type ReportLang,
  type ReportViews,
  reportUrl,
  svgDataUrl,
  type ViewRow,
} from "../api/reports";
import { type Command, usePageCommands } from "../commands";
import { LoadError, PageHeader, Skeleton } from "../components/PageHeader";
import { TableWrap } from "../components/TableWrap";
import { useProjectName } from "../components/useProjectName";
import { useErrorText, useT } from "../i18n/useT";
import { type DiffLayout, usePrefs } from "../prefs";
import { href } from "../router";

/** The layout in effect on a wide screen; below 40 rem it is always stacked (CSS). */
type Layout = "side" | "stacked";
function layoutOf(p: DiffLayout): Layout {
  return p === "stacked" ? "stacked" : "side";
}

function useLang(): ReportLang {
  const { l10n } = useLocalization();
  const first = [...l10n.bundles][0];
  return first?.locales[0] === "de" ? "de" : "en";
}

const SIDES = ["old", "new"] as const;
type Side = (typeof SIDES)[number];
const MARK_GLYPH: Record<ViewRow["mark"], string> = {
  removed: "−",
  added: "+",
  changed: "~",
  unchanged: "",
};

/** The rows of one version; rows without a side are on both (unchanged lines). */
export function rowsOf(rows: readonly ViewRow[], side: Side): ViewRow[] {
  return rows.filter((r) => r.side === undefined || r.side === side);
}

/**
 * One version as a table (ADR-0052 A-23). Old and new are told apart by the heading text and
 * glyph (− old, + new), the frame (dashed for old, solid for new) and the mark text in every
 * row; colour only repeats that. Below 40 rem each row is a card with its column names, so
 * nothing scrolls sideways (1.4.10).
 */
function SideTable({ view, side }: { view: RenderedView; side: Side }) {
  const t = useT();
  const id = useId();
  const rows = rowsOf(view.rows, side);
  const cols = [
    t("diff-page-col-element"),
    t("diff-page-col-kind"),
    t("diff-page-col-detail"),
    t("diff-page-col-mark"),
  ] as const;
  return (
    <section className={`lp-diffside lp-diffside--${side}`} aria-labelledby={`${id}-h`}>
      <h4 id={`${id}-h`} className="lp-diffside__head">
        <span className="lp-diffside__glyph" aria-hidden="true">
          {side === "old" ? "−" : "+"}
        </span>{" "}
        {t(`render-side-${side}`)}
      </h4>
      {rows.length === 0 ? (
        <p className="lp-note">{t("diff-page-side-empty")}</p>
      ) : (
        <TableWrap label={t("diff-page-table-side", { side: t(`render-side-${side}`) })}>
          <table className="lp-table lp-table--cards lp-table--diff">
            <caption className="lp-visually-hidden">
              {t("diff-page-table-side", { side: t(`render-side-${side}`) })}
            </caption>
            <thead>
              <tr>
                {cols.map((c) => (
                  <th key={c} scope="col">
                    {c}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((r, i) => (
                // Rows have no identity of their own; their order is fixed by the renderer.
                // biome-ignore lint/suspicious/noArrayIndexKey: stable order from the server
                <tr key={i} data-mark={r.mark}>
                  <th scope="row" className="lp-code" data-label={cols[0]}>
                    {r.element}
                  </th>
                  <td data-label={cols[1]}>{r.kind}</td>
                  <td className="lp-code" data-label={cols[2]}>
                    {r.detail}
                  </td>
                  <td data-label={cols[3]}>
                    {r.mark === "unchanged" ? (
                      t("render-mark-unchanged")
                    ) : (
                      <strong>
                        <span aria-hidden="true">{MARK_GLYPH[r.mark]} </span>
                        {t(`render-mark-${r.mark}`)}
                      </strong>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </TableWrap>
      )}
    </section>
  );
}

/**
 * One rendered view: the drawing and its table alternative, one table per version. The
 * drawing fits the width of the screen unless the person asks for its full size (then it
 * scrolls inside a focusable region, which 1.4.10 allows for drawings).
 */
export function RenderedViewFigure({ view, layout }: { view: RenderedView; layout: Layout }) {
  const t = useT();
  const descId = useId();
  const [full, setFull] = useState(false);
  return (
    <figure className="lp-figure">
      <div className="lp-figure__tools">
        <button
          type="button"
          className="lp-button lp-button--small"
          aria-pressed={full}
          onClick={() => setFull((f) => !f)}
        >
          {t("diff-page-full-size")}
        </button>
      </div>
      <div className="lp-figure__drawing" data-full={full}>
        {full ? (
          <TableWrap label={view.title}>
            <img src={svgDataUrl(view.svg)} alt={view.title} aria-describedby={descId} />
          </TableWrap>
        ) : (
          <img src={svgDataUrl(view.svg)} alt={view.title} aria-describedby={descId} />
        )}
      </div>
      <figcaption id={descId}>{view.desc}</figcaption>
      {view.note !== undefined && <p className="lp-note">{view.note}</p>}
      <h4 className="lp-diff-tables__head">{t("diff-page-table")}</h4>
      <div className="lp-diffsides" data-layout={layout}>
        {SIDES.map((s) => (
          <SideTable key={s} view={view} side={s} />
        ))}
      </div>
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
  const { prefs, update } = usePrefs();
  const layout = layoutOf(prefs.diff);
  const count = views?.changes.filter((c) => c.view !== undefined).length ?? 0;
  const step = useCallback(
    (d: 1 | -1) => {
      if (count === 0) return false;
      setSelected((i) => (Math.min(i, count - 1) + d + count) % count);
      return true;
    },
    [count],
  );
  const toggleLayout = useCallback(() => {
    update({ diff: layout === "side" ? "stacked" : "side" });
    return true;
  }, [layout, update]);
  const commands = useMemo<Command[]>(
    () => [
      { id: "next-change", label: t("kbd-next-change"), action: "next-change", run: () => step(1) },
      {
        id: "previous-change",
        label: t("kbd-previous-change"),
        action: "previous-change",
        run: () => step(-1),
      },
      {
        id: "diff-layout",
        label: layout === "side" ? t("diff-page-cmd-stacked") : t("diff-page-cmd-side"),
        action: "diff-layout",
        run: toggleLayout,
      },
      {
        id: "back",
        label: t("diff-page-back"),
        run: () => {
          window.location.hash = href({ name: "analysis", pid, aid });
          return true;
        },
      },
    ],
    [t, step, layout, toggleLayout, pid, aid],
  );
  usePageCommands(commands);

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

  const projectName = useProjectName(pid);
  const crumbs = [
    { label: t("projects-heading"), href: href({ name: "projects" }) },
    { label: projectName, href: href({ name: "project", pid }) },
    { label: aid, href: href({ name: "analysis", pid, aid }) },
    { label: t("diff-page-heading") },
  ];

  if (error !== null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1}>
        <PageHeader crumbs={crumbs} title={t("diff-page-heading")} />
        <LoadError message={error} />
      </main>
    );
  }
  if (views === null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1} aria-busy="true">
        <PageHeader crumbs={crumbs} title={t("loading")} />
        <Skeleton />
      </main>
    );
  }
  const drawable = views.changes.filter((c) => c.view !== undefined);
  const index = Math.min(selected, Math.max(drawable.length - 1, 0));
  const current = drawable[index];
  return (
    <main className="lp-main lp-main--wide" id="main" tabIndex={-1}>
      <PageHeader
        crumbs={crumbs}
        title={t("diff-page-heading")}
        intro={t("diff-page-intro")}
        actions={
          <a className="lp-button" href={href({ name: "analysis", pid, aid })}>
            <span aria-hidden="true">← </span>
            {t("diff-page-back")}
          </a>
        }
      />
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
            <div className="lp-diff-toolbar">
              <div className="lp-field lp-diff-toolbar__select">
                <label htmlFor={selectId}>{t("diff-page-select")}</label>
                <select
                  id={selectId}
                  className="lp-input"
                  value={index}
                  onChange={(e) => setSelected(Number(e.target.value))}
                  aria-describedby={`${selectId}-pos`}
                >
                  {drawable.map((c, i) => (
                    <option key={c.id} value={i}>
                      {`${i + 1}. ${label(c)}`}
                    </option>
                  ))}
                </select>
                <p id={`${selectId}-pos`} className="lp-note" aria-live="polite">
                  {t("diff-page-position", { n: index + 1, total: drawable.length })}
                </p>
              </div>
              {drawable.length > 1 && (
                <p className="lp-button-row lp-diff-toolbar__step">
                  <button type="button" className="lp-button" onClick={() => step(-1)}>
                    <span aria-hidden="true">← </span>
                    {t("diff-page-previous")}
                  </button>
                  <button type="button" className="lp-button" onClick={() => step(1)}>
                    {t("diff-page-next")}
                    <span aria-hidden="true"> →</span>
                  </button>
                </p>
              )}
              <fieldset className="lp-segmented lp-diff-layout">
                <legend>{t("diff-page-layout")}</legend>
                {(["side", "stacked"] as const).map((l) => (
                  <button
                    key={l}
                    type="button"
                    className="lp-button lp-button--seg"
                    aria-pressed={layout === l}
                    onClick={() => update({ diff: l })}
                  >
                    {t(`diff-page-layout-${l}`)}
                  </button>
                ))}
              </fieldset>
            </div>
            <RenderedViewFigure view={current.view} layout={layout} />
          </>
        )}
        {views.diagrams.map((d) => (
          <RenderedViewFigure key={`${d.unit}/${d.network}`} view={d.view} layout={layout} />
        ))}
      </section>
    </main>
  );
}
