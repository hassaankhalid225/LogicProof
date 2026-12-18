import { LocalizationProvider } from "@fluent/react";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { matchCommands, pageCommands } from "../commands";
import { createLocalization } from "../i18n";
import { analysisDetail, fetchStub } from "../test/fixtures";
import { AnalysisPage } from "./AnalysisPage";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function setup(detail = analysisDetail(), lang: "en" | "de" = "en") {
  const stub = fetchStub({
    "GET /api/v1/projects/P-0001/analyses/CA-0001": { status: 200, body: detail },
    "GET /api/v1/projects/P-0001": {
      status: 200,
      body: {
        id: "P-0001",
        name: "Press line",
        my_roles: ["author"],
        members: [],
        analyses: [],
        can_create_analysis: true,
        input_root_label: "inputs",
      },
    },
  });
  vi.stubGlobal("fetch", vi.fn(stub.impl));
  render(
    <LocalizationProvider l10n={createLocalization(lang)}>
      <AnalysisPage pid="P-0001" aid="CA-0001" />
    </LocalizationProvider>,
  );
}

describe("AnalysisPage", () => {
  it("lists Unknown first, then Affected, then Not affected", async () => {
    setup();
    const section = (await screen.findByRole("heading", { name: "Safety functions" })).closest(
      "section",
    );
    if (section === null) throw new Error("no section");
    const cards = within(section).getAllByRole("article");
    const order = cards.map((c) => within(c).getByRole("heading", { level: 4 }).textContent);
    expect(order).toEqual([
      "SF-05 Function SF-05",
      "SF-09 Function SF-09",
      "SF-03 Function SF-03",
      "SF-01 Function SF-01",
    ]);
    // The unexpected verdict is shown as Unknown.
    expect(within(cards[1] as HTMLElement).getByText("Unknown")).toBeDefined();
  });

  it("lists a variable-index contributor once, with the elements it reaches (ADR-0061)", async () => {
    for (const [lang, summary, one] of [
      ["en", "2 elements reached", "1 element reached"],
      ["de", "2 Elemente erreicht", "1 Element erreicht"],
    ] as const) {
      const detail = analysisDetail();
      const sf05 = detail.result.impact.functions.find((f) => f.id === "SF-05");
      if (sf05 === undefined) throw new Error("no SF-05");
      const c = {
        kind: "variable-index",
        reason: "variable-index",
        unit: "dev:cpu0/unit:::Main",
        unit_name: "Main",
        network: 1,
        op: 0,
      };
      sf05.incompleteness = {
        new: {
          top: false,
          counts: { "variable-index": 3 },
          contributors: [
            {
              ...c,
              location: '"ARR".a[*]',
              elements: ['"ARR".a[3]', '"ARR".a[10]'],
              writes_top: false,
            },
            { ...c, op: 1, location: '"ARR".a[*]', elements: ['"ARR".a[2]'], writes_top: false },
            { ...c, op: 2, location: '"ARR".a[2]', writes_top: false },
          ],
        },
      };
      setup(detail, lang);
      const card = (await screen.findByRole("heading", { name: "SF-05 Function SF-05" })).closest(
        "article",
      ) as HTMLElement;
      const items = within(card).getAllByRole("listitem");
      // Three contributors and three element rows: one line per contributor, not per element.
      expect(items.filter((li) => li.textContent?.startsWith("Main n1/op")).length).toBe(3);
      const group = within(card).getByText(summary).closest("details") as HTMLElement;
      expect(within(group).getByText('"ARR".a[3]')).toBeDefined();
      expect(within(group).getByText('"ARR".a[10]')).toBeDefined();
      expect(within(card).getByText(one)).toBeDefined();
      // The plain element write has no element list.
      const plain = within(card).getByText("Main n1/op2").closest("li") as HTMLElement;
      expect(plain.querySelector("details")).toBeNull();
      cleanup();
      vi.unstubAllGlobals();
    }
  });

  it("shows qualifiers, the evidence path and the suggested re-test", async () => {
    setup();
    const card = (await screen.findByRole("heading", { name: "SF-03 Function SF-03" })).closest(
      "article",
    ) as HTMLElement;
    expect(within(card).getByText("Timing")).toBeDefined();
    expect(within(card).getByText("Rule V2")).toBeDefined();
    const path = within(card).getByRole("group", { name: "Evidence path for SF-03" });
    expect(within(path).getByText("same scan")).toBeDefined();
    expect(screen.getByRole("rowheader", { name: /VT-03/ })).toBeDefined();
    expect(screen.getByText("SF-02")).toBeDefined();
  });

  it("offers the record download and a verify command once approved", async () => {
    const base = analysisDetail();
    setup(
      analysisDetail({
        summary: { ...base.summary, status: "approved" },
        approval: {
          approver: { actor_id: "person-2", display_name: "Rita Reviewer" },
          role: "safety-approver",
          at: "2026-12-16T10:00:00Z",
          reason: "Evidence path checked; VT-03 planned.",
          record_hash: base.record_hash,
          record_sha256: "9".repeat(64),
          key_id: "8".repeat(64),
          policy: "lp.four-eyes.default@1",
        },
      }),
    );
    const link = await screen.findByRole("link", { name: "Download change record" });
    expect(link.getAttribute("href")).toBe("/api/v1/projects/P-0001/analyses/CA-0001/record");
    expect(screen.getByText(/logicproof verify --pubkey/)).toBeDefined();
    expect(screen.getByText("Rita Reviewer (Safety approver)")).toBeDefined();
    // Approvals from before approval/v1 have no approval statement to download.
    expect(screen.queryByRole("link", { name: "Download approval statement" })).toBeNull();
    expect(screen.getByText(/logicproof verify --pubkey/).textContent).not.toContain("--approval");
  });

  it("offers the approval statement and binds the vendor list in the verify command", async () => {
    const base = analysisDetail();
    setup(
      analysisDetail({
        summary: { ...base.summary, status: "approved" },
        inputs: {
          ...base.inputs,
          vendor_compare_path: "press/vc.json",
          vendor_compare_typed_by: "person-00000000000000ee",
          vendor_compare_typist: {
            actor_id: "person-00000000000000ee",
            display_name: "Erik Engineer",
          },
        },
        approval: {
          approver: { actor_id: "person-2", display_name: "Rita Reviewer" },
          role: "safety-approver",
          at: "2026-12-16T10:00:00Z",
          reason: "Evidence path checked; VT-03 planned.",
          record_hash: base.record_hash,
          record_sha256: "9".repeat(64),
          key_id: "8".repeat(64),
          policy: "lp.four-eyes.default@1",
          approval_sha256: "7".repeat(64),
        },
      }),
    );
    const link = await screen.findByRole("link", { name: "Download approval statement" });
    expect(link.getAttribute("href")).toBe("/api/v1/projects/P-0001/analyses/CA-0001/approval");
    const cmd = screen.getByText(/logicproof verify --pubkey/).textContent ?? "";
    expect(cmd).toContain("--vendor-compare <press/vc.json>");
    expect(cmd).toContain("--approval CA-0001.approval.json");
    expect(screen.getByText("typed by Erik Engineer", { exact: false })).toBeDefined();
  });
});

describe("command palette: traceability graphs (ADR-0056 §4)", () => {
  afterEach(() => {
    window.location.hash = "";
  });

  async function traceCommands(query: string) {
    await screen.findByRole("heading", { name: "Safety functions" });
    // The functions arrive with the analysis; the page registers their commands then.
    await waitFor(() => expect(pageCommands().some((c) => c.id === "trace-SF-03")).toBe(true));
    return matchCommands(pageCommands(), query);
  }

  it("typing 'trace' finds one command per safety function and the current one", async () => {
    setup();
    const found = await traceCommands("trace");
    expect(found.map((c) => c.label)).toEqual([
      "Traceability graph of the current safety function",
      "Traceability graph of SF-05 Function SF-05",
      "Traceability graph of SF-09 Function SF-09",
      "Traceability graph of SF-03 Function SF-03",
      "Traceability graph of SF-01 Function SF-01",
    ]);
    // A function id narrows it to that function; running it opens its graph.
    const [one, ...rest] = await traceCommands("trace sf-03");
    expect(rest).toEqual([]);
    act(() => {
      one?.run();
    });
    expect(window.location.hash).toBe("#/projects/P-0001/analyses/CA-0001/trace/SF-03");
  });

  it("the current-function command follows focus and does nothing without one", async () => {
    setup();
    const current = (await traceCommands("trace current"))[0];
    expect(current?.id).toBe("trace-current");
    expect(current?.run()).toBe(false);
    const card = screen.getByRole("heading", { name: "SF-01 Function SF-01" }).closest("article");
    act(() => (card as HTMLElement).focus());
    act(() => {
      expect(current?.run()).toBe(true);
    });
    expect(window.location.hash).toBe("#/projects/P-0001/analyses/CA-0001/trace/SF-01");
  });

  it("works in German, and 'trace' still finds the graphs", async () => {
    setup(analysisDetail(), "de");
    await screen.findByRole("heading", { name: "Sicherheitsfunktionen" });
    await waitFor(() => expect(pageCommands().some((c) => c.id === "trace-SF-03")).toBe(true));
    for (const q of ["trace", "rückverfolgung", "ruckverfolgungsgraph sf-05"]) {
      const labels = matchCommands(pageCommands(), q).map((c) => c.label);
      expect(labels).toContain("Rückverfolgungsgraph von SF-05 Function SF-05");
    }
  });
});
