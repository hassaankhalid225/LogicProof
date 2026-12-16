import { LocalizationProvider } from "@fluent/react";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ReportViews } from "../api/reports";
import { createLocalization, type Locale } from "../i18n";
import { parseHash } from "../router";
import { fetchStub } from "../test/fixtures";
import { ChangesPage } from "./ChangesPage";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const SVG = '<svg xmlns="http://www.w3.org/2000/svg" role="img"><title>t</title></svg>';

function views(lang: "en" | "de"): ReportViews {
  return {
    schema: "logicproof.report-views/1",
    lang,
    report_sha256: "a".repeat(64),
    impact_hash: "b".repeat(64),
    changes: [
      {
        id: "c1",
        element: "Main n1/op0",
        categories: ["logic"],
        view: {
          title: "Main n1/op0",
          desc: "Lines removed: 1; added: 1; unchanged: 0.",
          svg: SVG,
          rows: [
            {
              side: "old",
              element: "1",
              kind: "Line",
              detail: '"Q" := "a" AND "b"',
              mark: "removed",
            },
            { side: "new", element: "1", kind: "Line", detail: '"Q" := "a" OR "b"', mark: "added" },
          ],
        },
      },
      { id: "c2", element: "Main.member", categories: ["interface"] },
      {
        id: "c3",
        element: "Fb n2/op1",
        categories: [],
        view: { title: "Fb n2/op1", desc: "d", svg: SVG, rows: [] },
      },
    ],
    diagrams: [],
  };
}

function setup(locale: Locale = "en", status = 200) {
  const stub = fetchStub({
    [`GET /api/v1/projects/P-0001/analyses/CA-0001/report?format=views&lang=${locale}`]:
      status === 200
        ? { status, body: views(locale) }
        : { status, body: { status, code: "report.lang", detail: "", title: "", type: "" } },
  });
  vi.stubGlobal("fetch", vi.fn(stub.impl));
  render(
    <LocalizationProvider l10n={createLocalization(locale)}>
      <ChangesPage pid="P-0001" aid="CA-0001" />
    </LocalizationProvider>,
  );
  return stub;
}

describe("ChangesPage", () => {
  it("shows the drawing as an image with a table of the same content", async () => {
    setup();
    const img = await screen.findByRole("img", { name: "Main n1/op0" });
    expect(img.getAttribute("src")?.startsWith("data:image/svg+xml;charset=utf-8,")).toBe(true);
    const table = screen.getByRole("table", { name: "Table view" });
    const rows = within(table).getAllByRole("row");
    expect(rows).toHaveLength(3);
    // Marks are text in the table, not colour.
    expect(within(table).getByText("removed")).toBeDefined();
    expect(within(table).getByText("added")).toBeDefined();
    expect(within(table).getByText("Old version")).toBeDefined();
  });

  it("chooses the change with a labelled native select; elements without text are skipped", async () => {
    setup();
    const select = (await screen.findByLabelText("Changes", {
      selector: "select",
    })) as HTMLSelectElement;
    expect(
      within(select)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["1. Main n1/op0 (logic)", "2. Fb n2/op1"]);
    fireEvent.change(select, { target: { value: "1" } });
    expect(await screen.findByRole("img", { name: "Fb n2/op1" })).toBeDefined();
  });

  it("asks for the views in the page language and links the reports", async () => {
    const stub = setup("de");
    await screen.findByRole("img", { name: "Main n1/op0" });
    expect(stub.calls[0]?.url).toContain("lang=de");
    const links = screen.getAllByRole("link").map((a) => a.getAttribute("href") ?? "");
    expect(links.some((h) => h.endsWith("format=html&lang=en"))).toBe(true);
    expect(links.some((h) => h.endsWith("format=html&lang=de"))).toBe(true);
    expect(links.some((h) => h.includes("format=sarif"))).toBe(true);
    expect(screen.getByText("Tabellenansicht", { selector: "caption" })).toBeDefined();
  });

  it("reports an API error as an alert", async () => {
    setup("en", 400);
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Unknown report language");
  });

  it("has a route", () => {
    expect(parseHash("#/projects/P-0001/analyses/CA-0001/changes")).toEqual({
      name: "changes",
      pid: "P-0001",
      aid: "CA-0001",
    });
    expect(parseHash("#/projects/P-0001/analyses/CA-0001/changes/x").name).toBe("not-found");
  });
});
