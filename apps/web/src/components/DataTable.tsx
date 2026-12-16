import { type ReactNode, useId, useMemo, useState } from "react";
import { useT } from "../i18n/useT";
import { usePrefs } from "../prefs";
import { TableWrap } from "./TableWrap";

export type Column<T> = {
  key: string;
  header: string;
  cell: (row: T) => ReactNode;
  /** Sort key; columns without one are not sortable. */
  sort?: (row: T) => string | number;
  /** Text the filter searches; defaults to the sort key when it is text. */
  text?: (row: T) => string;
  numeric?: boolean;
  /** The row's header cell (`<th scope="row">`); one column per table. */
  rowHeader?: boolean;
};

type Sort = { key: string; dir: "ascending" | "descending" } | null;

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** Sorted copy; ties keep the given order (stable), so the default order is the server's. */
export function sortRows<T>(rows: readonly T[], col: Column<T> | undefined, sort: Sort): T[] {
  if (sort === null || col?.sort === undefined) return [...rows];
  const key = col.sort;
  const sign = sort.dir === "ascending" ? 1 : -1;
  return rows
    .map((r, i) => ({ r, i, k: key(r) }))
    .sort((a, b) => {
      const c =
        typeof a.k === "number" && typeof b.k === "number"
          ? a.k - b.k
          : collator.compare(String(a.k), String(b.k));
      return c === 0 ? a.i - b.i : sign * c;
    })
    .map((x) => x.r);
}

/** Rows whose searchable text contains every word of the query (case-insensitive). */
export function filterRows<T>(rows: readonly T[], cols: readonly Column<T>[], q: string): T[] {
  const words = q.toLocaleLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [...rows];
  return rows.filter((r) => {
    const hay = cols
      .map((c) => (c.text ?? (c.sort as ((row: T) => string | number) | undefined))?.(r) ?? "")
      .join(" ")
      .toLocaleLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

/**
 * A data table with filter, sortable columns (buttons with `aria-sort`), pages of the size the
 * user chose (ADR-0049), a sticky header and clear empty states. The caption names the table;
 * `filterLabel` names the search field. On narrow screens each row becomes a card that
 * repeats the column names (CSS, `data-label`).
 */
export function DataTable<T>({
  caption,
  captionHidden = false,
  rows,
  columns,
  rowKey,
  empty,
  filterLabel,
  initialSort = null,
}: {
  caption: string;
  captionHidden?: boolean;
  rows: readonly T[];
  columns: readonly Column<T>[];
  rowKey: (row: T) => string;
  /** Text when there are no rows at all. */
  empty: ReactNode;
  /** Shows the filter field with this label (when there is more than one row). */
  filterLabel?: string | undefined;
  initialSort?: Sort;
}) {
  const t = useT();
  const id = useId();
  const { prefs } = usePrefs();
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<Sort>(initialSort);
  const [page, setPage] = useState(0);
  const sortCol = columns.find((c) => c.key === sort?.key);
  const shown = useMemo(
    () => sortRows(filterRows(rows, columns, query), sortCol, sort),
    [rows, columns, query, sortCol, sort],
  );
  if (rows.length === 0) return <div className="lp-empty">{empty}</div>;

  const size = prefs.rows;
  const pages = Math.max(1, Math.ceil(shown.length / size));
  const current = Math.min(page, pages - 1);
  const slice = shown.slice(current * size, current * size + size);
  const from = shown.length === 0 ? 0 : current * size + 1;
  const to = current * size + slice.length;

  function toggle(key: string) {
    setSort((s) =>
      s?.key === key
        ? s.dir === "ascending"
          ? { key, dir: "descending" }
          : null
        : { key, dir: "ascending" },
    );
    setPage(0);
  }

  return (
    <div className="lp-datatable">
      {filterLabel !== undefined && rows.length > 1 && (
        <div className="lp-datatable__tools">
          <div className="lp-field lp-field--inline">
            <label htmlFor={`${id}-q`}>{filterLabel}</label>
            <input
              id={`${id}-q`}
              type="search"
              className="lp-input lp-input--search"
              value={query}
              data-shortcut="search"
              onChange={(e) => {
                setQuery(e.target.value);
                setPage(0);
              }}
              aria-describedby={`${id}-count`}
              autoComplete="off"
              spellCheck={false}
            />
          </div>
        </div>
      )}
      <p id={`${id}-count`} className="lp-note lp-datatable__count" aria-live="polite">
        {query.trim() === "" && pages === 1
          ? t("table-count", { n: rows.length })
          : t("table-showing", { from, to, n: shown.length, total: rows.length })}
      </p>
      {shown.length === 0 ? (
        <div className="lp-empty">
          <p>{t("table-no-match", { q: query.trim() })}</p>
          <p>
            <button type="button" className="lp-button" onClick={() => setQuery("")}>
              {t("table-clear-filter")}
            </button>
          </p>
        </div>
      ) : (
        <TableWrap label={caption}>
          <table className="lp-table lp-table--cards">
            <caption className={captionHidden ? "lp-visually-hidden" : undefined}>
              {caption}
            </caption>
            <thead>
              <tr>
                {columns.map((c) => {
                  const dir = sort?.key === c.key ? sort.dir : undefined;
                  return (
                    <th
                      key={c.key}
                      scope="col"
                      className={c.numeric ? "lp-num" : undefined}
                      aria-sort={c.sort === undefined ? undefined : (dir ?? "none")}
                    >
                      {c.sort === undefined ? (
                        c.header
                      ) : (
                        <button type="button" className="lp-sort" onClick={() => toggle(c.key)}>
                          {c.header}
                          <span className="lp-sort__mark" aria-hidden="true">
                            {dir === "ascending" ? "▲" : dir === "descending" ? "▼" : "↕"}
                          </span>
                        </button>
                      )}
                    </th>
                  );
                })}
              </tr>
            </thead>
            <tbody>
              {slice.map((r) => (
                <tr key={rowKey(r)}>
                  {columns.map((c) =>
                    c.rowHeader ? (
                      <th
                        key={c.key}
                        scope="row"
                        data-label={c.header}
                        className={c.numeric ? "lp-num" : undefined}
                      >
                        {c.cell(r)}
                      </th>
                    ) : (
                      <td
                        key={c.key}
                        data-label={c.header}
                        className={c.numeric ? "lp-num" : undefined}
                      >
                        {c.cell(r)}
                      </td>
                    ),
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        </TableWrap>
      )}
      {pages > 1 && (
        <nav className="lp-pager" aria-label={t("table-pages", { caption })}>
          <button
            type="button"
            className="lp-button"
            disabled={current === 0}
            onClick={() => setPage(current - 1)}
          >
            {t("table-previous")}
          </button>
          <span className="lp-note">{t("table-page", { page: current + 1, pages })}</span>
          <button
            type="button"
            className="lp-button"
            disabled={current >= pages - 1}
            onClick={() => setPage(current + 1)}
          >
            {t("table-next")}
          </button>
        </nav>
      )}
    </div>
  );
}
