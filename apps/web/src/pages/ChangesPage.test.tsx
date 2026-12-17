import { LocalizationProvider } from "@fluent/react";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { type ReactNode, useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ReportViews } from "../api/reports";
import { createLocalization, type Locale } from "../i18n";
import { DEFAULT_PREFS, type Prefs, PrefsContext } from "../prefs";
import { parseHash } from "../router";
import { fetchStub } from "../test/fixtures";
import { ChangesPage, rowsOf } from "./ChangesPage";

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
      <WithPrefs>
        <ChangesPage pid="P-0001" aid="CA-0001" />
      </WithPrefs>
    </LocalizationProvider>,
  );
  return stub;
}

function WithPrefs({ children }: { children: ReactNode }) {
  const [prefs, setPrefs] = useState<Prefs>(DEFAULT_PREFS);
  return (
    <PrefsContext.Provider
      value={{
        prefs,
        update: (p) => setPrefs((x) => ({ ...x, ...p })),
        replace: setPrefs,
        persistent: true,
        locale: "en",
      }}
    >
      {children}
    </PrefsContext.Provider>
  );
}

describe("ChangesPage", () => {
  it("shows the drawing as an image with a table of the same content", async () => {
    setup();
    const img = await screen.findByRole("img", { name: "Main n1/op0" });
    expect(img.getAttribute("src")?.startsWith("data:image/svg+xml;charset=utf-8,")).toBe(true);
    // One table per version (ADR-0052 A-23), each named by its version.
    const old = screen.getByRole("table", { name: "Table view: Old version" });
    const neu = screen.getByRole("table", { name: "Table view: New version" });
    expect(within(old).getAllByRole("row")).toHaveLength(2);
    expect(within(neu).getAllByRole("row")).toHaveLength(2);
    // Marks are text in the table (with a glyph), not colour.
    expect(within(old).getByText("removed")).toBeDefined();
    expect(within(neu).getByText("added")).toBeDefined();
    expect(within(old).queryByText("added")).toBeNull();
    // Each version is a named section with a text heading and a glyph.
    const oldSection = screen.getByRole("region", { name: "Old version" });
    expect(oldSection.className).toContain("lp-diffside--old");
    expect(screen.getByRole("region", { name: "New version" }).className).toContain(
      "lp-diffside--new",
    );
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
    expect(
      screen.getByText("Tabellenansicht: Alte Version", { selector: "caption" }),
    ).toBeDefined();
  });

  it("lays the versions out side by side or stacked, from the preference", async () => {
    setup();
    await screen.findByRole("img", { name: "Main n1/op0" });
    const sides = document.querySelector(".lp-diffsides");
    expect(sides?.getAttribute("data-layout")).toBe("side");
    const stacked = screen.getByRole("button", { name: "Stacked" });
    expect(stacked.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(stacked);
    expect(document.querySelector(".lp-diffsides")?.getAttribute("data-layout")).toBe("stacked");
    expect(screen.getByRole("button", { name: "Stacked" }).getAttribute("aria-pressed")).toBe(
      "true",
    );
  });

  it("steps through the changes with buttons and says where it is", async () => {
    setup();
    await screen.findByRole("img", { name: "Main n1/op0" });
    expect(screen.getByText("Change 1 of 2")).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Next change" }));
    expect(await screen.findByRole("img", { name: "Fb n2/op1" })).toBeDefined();
    expect(screen.getByText("Change 2 of 2")).toBeDefined();
    // Wraps round.
    fireEvent.click(screen.getByRole("button", { name: "Next change" }));
    expect(await screen.findByRole("img", { name: "Main n1/op0" })).toBeDefined();
    // The drawing fits the width unless asked for at full size.
    const full = screen.getByRole("button", { name: "Drawing at full size" });
    expect(document.querySelector(".lp-figure__drawing")?.getAttribute("data-full")).toBe("false");
    fireEvent.click(full);
    expect(full.getAttribute("aria-pressed")).toBe("true");
  });

  it("puts unchanged rows on both sides", () => {
    const rows = [
      { side: "old" as const, element: "1", kind: "Line", detail: "a", mark: "removed" as const },
      { element: "2 / 2", kind: "Line", detail: "b", mark: "unchanged" as const },
      { side: "new" as const, element: "1", kind: "Line", detail: "c", mark: "added" as const },
    ];
    expect(rowsOf(rows, "old").map((r) => r.detail)).toEqual(["a", "b"]);
    expect(rowsOf(rows, "new").map((r) => r.detail)).toEqual(["b", "c"]);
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
