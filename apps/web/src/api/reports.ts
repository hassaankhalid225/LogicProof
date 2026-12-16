// Report downloads and the language-specific diff views of an analysis (ADR-0035). Same
// origin only; the server builds everything from the stored analysis.
import { ApiError, UNAUTHORIZED_EVENT } from "./client";

const base = "/api/v1";
const enc = encodeURIComponent;

export type ReportFormat = "html" | "json" | "sarif";
export type ReportLang = "en" | "de";

/** Download URL of the report (a plain link: GET needs no CSRF token). */
export function reportUrl(pid: string, aid: string, format: ReportFormat, lang: ReportLang) {
  return `${base}/projects/${enc(pid)}/analyses/${enc(aid)}/report?format=${format}&lang=${lang}`;
}

/** One row of the text alternative of a rendered view. */
export interface ViewRow {
  side?: "old" | "new";
  element: string;
  kind: string;
  detail: string;
  mark: "unchanged" | "changed" | "added" | "removed";
}

/** A rendered view: accessible SVG plus the same content as rows. */
export interface RenderedView {
  title: string;
  desc: string;
  svg: string;
  note?: string;
  rows: ViewRow[];
}

export interface ChangeView {
  id: string;
  element: string;
  categories: string[];
  view?: RenderedView;
}

export interface DiagramView {
  unit: string;
  network: number;
  view: RenderedView;
}

/** `logicproof.report-views/1`. */
export interface ReportViews {
  schema: string;
  lang: ReportLang;
  report_sha256: string;
  impact_hash: string;
  changes: ChangeView[];
  diagrams: DiagramView[];
}

/** Fetches the diff views in a language. */
export async function fetchViews(pid: string, aid: string, lang: ReportLang): Promise<ReportViews> {
  const path = `${base}/projects/${enc(pid)}/analyses/${enc(aid)}/report?format=views&lang=${lang}`;
  let res: Response;
  try {
    res = await fetch(path, {
      headers: { Accept: "application/json" },
      credentials: "same-origin",
    });
  } catch {
    throw new ApiError(0, "network.unreachable", [], "");
  }
  const text = await res.text();
  let data: unknown = null;
  try {
    data = text === "" ? null : JSON.parse(text);
  } catch {
    data = null;
  }
  if (!res.ok) {
    if (res.status === 401) window.dispatchEvent(new Event(UNAUTHORIZED_EVENT));
    const rec = typeof data === "object" && data !== null ? (data as Record<string, unknown>) : {};
    const code = typeof rec.code === "string" ? rec.code : "server.internal";
    const detail = typeof rec.detail === "string" ? rec.detail : "";
    throw new ApiError(res.status, code, [], detail);
  }
  return data as ReportViews;
}

/** The SVG as an image source: shown with `<img>`, so no markup from the server is inserted
 * into the page and the page's CSP (`img-src 'self' data:`) applies. */
export function svgDataUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}
