import { LocalizationProvider } from "@fluent/react";
import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
// The press golden graph (SYNTHETIC, lp-impact): the expanded form the server answers.
import pressGolden from "../../../../../crates/lp-impact/tests/golden/press-trace.json?raw";
import type { FunctionTrace, TraceResponse, TraceTruncated } from "../../api/trace";
import { createLocalization } from "../../i18n";
import { TracePage } from "../../pages/TracePage";
import { fetchStub } from "../../test/fixtures";

// ADR-0045: a large graph is answered in part with a `truncated` member; the page says so in
// words above both views, in EN and DE, and shows nothing about truncation otherwise.

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const press = JSON.parse(pressGolden) as { functions: FunctionTrace[] };
const sf03 = press.functions.find((f) => f.id === "SF-03") as FunctionTrace;

const TRUNCATED: TraceTruncated = {
  node_limit: 250,
  edge_limit: 1000,
  nodes_total: 2219,
  nodes_shown: 250,
  edges_total: 35778,
  edges_shown: 1000,
  hidden_nodes: { affected: 0, unknown: 1700, none: 269 },
  hidden_edges: { affected: 3, unknown: 30000, none: 4775 },
};

function renderPage(truncated: TraceTruncated | undefined, locale: "en" | "de") {
  const body: TraceResponse = {
    analysis_id: "CA-0001",
    schema: "logicproof.trace/2",
    analysis_version: "lp-analysis/4",
    impact_hash: "a".repeat(64),
    trace_hash: "b".repeat(64),
    result_sha256: "c".repeat(64),
    function: sf03,
    ...(truncated === undefined ? {} : { truncated }),
  };
  const stub = fetchStub({
    "GET /api/v1/projects/P-0001/analyses/CA-0001/trace/SF-03": { status: 200, body },
  });
  vi.stubGlobal("fetch", vi.fn(stub.impl));
  return render(
    <LocalizationProvider l10n={createLocalization(locale)}>
      <TracePage pid="P-0001" aid="CA-0001" sf="SF-03" />
    </LocalizationProvider>,
  );
}

describe("TracePage with a truncated graph (ADR-0045)", () => {
  it("states how much is shown and what is not, by impact state", async () => {
    renderPage(TRUNCATED, "en");
    const note = await screen.findByTestId("trace-truncated");
    const text = note.textContent ?? "";
    // Numbers in the locale's grouping (Fluent NUMBER).
    expect(text).toContain("shown are 250 of 2,219 elements and 1,000 of 35,778 connections");
    expect(text).toContain(
      "Elements not shown: 0 affected, 1,700 unknown, 269 not on a change path.",
    );
    expect(text).toContain(
      "Connections not shown: 3 affected, 30,000 unknown, 4,775 not on a change path.",
    );
    expect(text).toContain("Always shown: every element on the change path");
    // A warning in words and a glyph, not colour alone; not an alert.
    expect(within(note).getByText("!")).toBeTruthy();
    expect(note.querySelector("[role=alert]")).toBeNull();
    // Above the graph and the table switch, so both views carry it.
    const svg = await screen.findByTestId("trace-svg");
    expect(note.compareDocumentPosition(svg) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("says it in German too", async () => {
    renderPage(TRUNCATED, "de");
    const note = await screen.findByTestId("trace-truncated");
    expect(note.textContent).toContain(
      "Angezeigt werden 250 von 2.219 Elementen und 1.000 von 35.778 Verbindungen",
    );
    expect(note.textContent).toContain("1.700 unbekannt");
  });

  it("shows no note for a whole graph", async () => {
    renderPage(undefined, "en");
    await screen.findByTestId("trace-svg");
    expect(screen.queryByTestId("trace-truncated")).toBeNull();
  });
});
