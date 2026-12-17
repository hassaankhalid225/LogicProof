import { LocalizationProvider } from "@fluent/react";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
// The golden graphs of lp-impact (SYNTHETIC press project): the web test reads the same
// bytes the Rust golden test pins, so the page is tested on real analysis output.
import pressGolden from "../../../../../crates/lp-impact/tests/golden/press-trace.json?raw";
import type { FunctionTrace, TraceResponse } from "../../api/trace";
import { pageActions } from "../../commands";
import { createLocalization, FTL_SOURCES, SUPPORTED_LOCALES } from "../../i18n";
import { AnalysisPage } from "../../pages/AnalysisPage";
import { TracePage } from "../../pages/TracePage";
import { href, parseHash } from "../../router";
import { DEFAULT_KEYS, useGlobalShortcuts } from "../../shortcuts";
import { analysisDetail, fetchStub } from "../../test/fixtures";
import { layout, MIN_SCALE, NODE_H, NODE_W, neighbour } from "./layout";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const press = JSON.parse(pressGolden) as { impact_hash: string; functions: FunctionTrace[] };

function pressFn(id: string): FunctionTrace {
  const f = press.functions.find((x) => x.id === id);
  if (f === undefined) throw new Error(`no ${id}`);
  return f;
}

const n = (over: Partial<FunctionTrace["nodes"][number]>): FunctionTrace["nodes"][number] => ({
  id: "x",
  kind: "standard-block",
  role: "logic",
  label: "X",
  versions: ["old", "new"],
  changes: [],
  impact: "none",
  on_path: false,
  unchanged_affected: false,
  declared: false,
  widened: false,
  members: [],
  ...over,
});

const e = (from: string, to: string, over: Partial<FunctionTrace["edges"][number]> = {}) => ({
  from,
  to,
  kinds: ["D"],
  via: [],
  via_total: 0,
  call: false,
  versions: ["old", "new"],
  impact: "none",
  on_path: false,
  ...over,
});

/** Every element kind, a cycle, a call-only edge, unknown and affected marks. */
const SYNTH: FunctionTrace = {
  id: "SF-07",
  name: "Two-hand control",
  verdict: "unknown",
  rule: "V3 widened",
  reason: "a change reaches an output only on a widened path",
  modes: { new: "ci" },
  nodes: [
    n({ id: "in:a", kind: "sensor", role: "input", label: '"hand_left"', declared: true }),
    n({
      id: "external-writes-unknown",
      kind: "external-write",
      role: "input",
      label: "",
      impact: "unknown",
      basis: "widened-change-path",
      members: ['"Cell".mode', '"HMI".req'],
    }),
    n({ id: "start-values", kind: "start-values", role: "input", label: "" }),
    n({
      id: "unit:A",
      label: "Prep",
      impact: "affected",
      basis: "change-path",
      on_path: true,
      changes: ["c1"],
    }),
    n({ id: "collapsed:unit:B1", kind: "collapsed", label: "", members: ["B1", "B2", "B3"] }),
    n({
      id: "unit:P",
      kind: "opaque-block",
      label: "Vendor",
      impact: "unknown",
      basis: "content-not-visible",
    }),
    n({
      id: "unit:F",
      kind: "f-block",
      label: "TwoHand",
      impact: "affected",
      basis: "change-path",
      on_path: true,
      unchanged_affected: true,
    }),
    n({ id: "unknown-code", kind: "unknown-code", label: "", impact: "unknown" }),
    n({
      id: "out:q",
      kind: "actuator",
      role: "output",
      label: '"press_valve"',
      impact: "affected",
      basis: "change-path",
      on_path: true,
      declared: true,
    }),
  ],
  edges: [
    e("in:a", "unit:A"),
    e("external-writes-unknown", "unit:P", {
      kinds: ["E"],
      impact: "unknown",
      basis: "widened-change-path",
      via: ['"HMI".req'],
      via_total: 3,
    }),
    e("start-values", "unit:A", { kinds: ["R"] }),
    e("unit:A", "unit:F", { impact: "affected", basis: "change-path", on_path: true }),
    e("unit:A", "collapsed:unit:B1"),
    e("collapsed:unit:B1", "unit:F"),
    e("unit:F", "unit:A", { kinds: ["NS"] }),
    e("unit:A", "unit:P", { kinds: [], call: true }),
    e("unit:P", "unit:F", { impact: "unknown", basis: "widened-change-path" }),
    e("unknown-code", "unit:F", { kinds: ["D"], impact: "unknown" }),
    e("unit:F", "out:q", { impact: "affected", basis: "change-path", on_path: true }),
  ],
  path: {
    version: "new",
    hops: ["Op Prep n1/op0", "  --P--> Fi TwoHand", "  --D--> Op TwoHand n2/op0"],
    steps: [
      { node: "unit:A", lines: [0] },
      { node: "unit:F", lines: [1, 2] },
      { node: "out:q", lines: [] },
    ],
  },
  unchanged_paths: [],
  notes: [],
};

function response(fn: FunctionTrace): TraceResponse {
  return {
    analysis_id: "CA-0001",
    schema: "logicproof.trace/1",
    analysis_version: "lp-analysis/4",
    impact_hash: "a".repeat(64),
    trace_hash: "b".repeat(64),
    result_sha256: "c".repeat(64),
    function: fn,
  };
}

function renderPage(fn: FunctionTrace | null, locale: "en" | "de" = "en", code = "") {
  const url = `/api/v1/projects/P-0001/analyses/CA-0001/trace/${fn?.id ?? "SF-09"}`;
  const stub = fetchStub({
    [`GET ${url}`]:
      fn === null
        ? { status: 404, body: { status: 404, code, detail: "", title: "Not found" } }
        : { status: 200, body: response(fn) },
  });
  vi.stubGlobal("fetch", vi.fn(stub.impl));
  return render(
    <LocalizationProvider l10n={createLocalization(locale)}>
      <Keys />
      <TracePage pid="P-0001" aid="CA-0001" sf={fn?.id ?? "SF-09"} />
    </LocalizationProvider>,
  );
}

/** The shell's shortcut handler (page keys such as `x` run through it, ADR-0052). */
function Keys() {
  useGlobalShortcuts({ enabled: true, keys: DEFAULT_KEYS, onHelp: () => undefined, pageActions });
  return null;
}

/** Graph node ids and edge keys, then switch to the table and read its rows. */
async function graphAndTable(fn: FunctionTrace, locale: "en" | "de" = "en") {
  const { container } = renderPage(fn, locale);
  await screen.findByTestId("trace-svg");
  const svgNodes = [...container.querySelectorAll("svg [data-node-id]")].map((x) =>
    x.getAttribute("data-node-id"),
  );
  const svgEdges = [...container.querySelectorAll("svg [data-edge]")].map((x) =>
    x.getAttribute("data-edge"),
  );
  const tableButton = screen.getByRole("button", { name: locale === "en" ? "Table" : "Tabelle" });
  fireEvent.click(tableButton);
  const nodeRows = within(screen.getByTestId("trace-node-table"))
    .getAllByRole("row")
    .slice(1)
    .map((r) => r.getAttribute("data-node-id"));
  const edgeRows = within(screen.getByTestId("trace-edge-table"))
    .getAllByRole("row")
    .slice(1)
    .map((r) => r.getAttribute("data-edge"));
  return { container, svgNodes, svgEdges, nodeRows, edgeRows };
}

describe("trace route", () => {
  it("parses and links the graph of one safety function", () => {
    const r = parseHash("#/projects/P-0001/analyses/CA-0001/trace/SF-03");
    expect(r).toEqual({ name: "trace", pid: "P-0001", aid: "CA-0001", sf: "SF-03" });
    expect(href(r)).toBe("#/projects/P-0001/analyses/CA-0001/trace/SF-03");
    expect(parseHash("#/projects/P-0001/analyses/CA-0001/trace/SF.1_a-b").name).toBe("trace");
  });

  it("refuses malformed function ids and extra parts", () => {
    for (const h of [
      "#/projects/P-0001/analyses/CA-0001/trace/",
      "#/projects/P-0001/analyses/CA-0001/trace/-SF",
      "#/projects/P-0001/analyses/CA-0001/trace/SF%2F1",
      "#/projects/P-0001/analyses/CA-0001/trace/SF-03/x",
      "#/projects/P-0001/analyses/CA-0001/graph/SF-03",
    ]) {
      expect(parseHash(h).name, h).toBe("not-found");
    }
  });
});

describe("layout", () => {
  it("is a pure function: sources left, actuators right, every node and edge placed", () => {
    for (const fn of [SYNTH, ...press.functions]) {
      const a = layout(fn.nodes, fn.edges);
      const b = layout(structuredClone(fn.nodes), structuredClone(fn.edges));
      expect(JSON.stringify([...a.byId.values()].map((p) => [p.node.id, p.x, p.y]))).toBe(
        JSON.stringify([...b.byId.values()].map((p) => [p.node.id, p.x, p.y])),
      );
      expect(a.edges.map((x) => x.d)).toEqual(b.edges.map((x) => x.d));
      expect(a.nodes).toHaveLength(fn.nodes.length);
      expect(a.edges).toHaveLength(fn.edges.length);
      const last = a.columns.length - 1;
      for (const p of a.nodes) {
        if (p.node.role === "input") expect(p.col).toBe(0);
        else if (p.node.role === "output") expect(p.col).toBe(last);
        else expect(p.col > 0 && p.col < last).toBe(true);
      }
      // No two nodes share a position.
      const pos = new Set(a.nodes.map((p) => `${p.x},${p.y}`));
      expect(pos.size).toBe(a.nodes.length);
    }
  });

  it("puts a data successor right of its source and survives cycles", () => {
    const l = layout(SYNTH.nodes, SYNTH.edges);
    const col = (id: string) => l.byId.get(id)?.col ?? -1;
    expect(col("unit:F")).toBeGreaterThan(col("unit:A"));
    expect(col("collapsed:unit:B1")).toBeGreaterThan(col("unit:A"));
    // The back edge F → A (next scan) is drawn as a loop.
    expect(l.edges.find((x) => x.edge.from === "unit:F" && x.edge.to === "unit:A")?.back).toBe(
      true,
    );
  });

  it("moves between neighbours with the arrow keys", () => {
    const l = layout(SYNTH.nodes, SYNTH.edges);
    expect(neighbour(l, "unit:F", "right")).toBe("out:q");
    expect(neighbour(l, "out:q", "left")).toBe("unit:F");
    expect(neighbour(l, "in:a", "right")).toBe("unit:A");
    const first = l.columns[0]?.[0] as string;
    expect(neighbour(l, "unit:F", "first")).toBe(first);
    expect(neighbour(l, first, "up")).toBe(first);
    expect(neighbour(l, first, "left")).toBe(first);
  });
});

/**
 * How far a node's drawing reaches beyond its box: the step badge (circle r = 12 at the
 * node's corner), the focus ring (6), the stacked "collapsed" shape (8 right, 8 up).
 */
const BLEED = { left: 12, top: 12, right: 8, bottom: 6 };

/** Every node with its decorations inside the viewBox: the problems found. */
function outside(fn: FunctionTrace): string[] {
  const l = layout(fn.nodes, fn.edges);
  return l.nodes
    .filter(
      (p) =>
        p.x - BLEED.left < 0 ||
        p.y - BLEED.top < 0 ||
        p.x + NODE_W + BLEED.right > l.width ||
        p.y + NODE_H + BLEED.bottom > l.height,
    )
    .map((p) => `${p.node.id} at ${p.x},${p.y} in ${l.width}x${l.height}`);
}

describe("graph fits its drawing (ADR-0039 follow-up)", () => {
  it("places every node with its decorations inside the viewBox", () => {
    const wide: FunctionTrace = {
      ...SYNTH,
      nodes: [
        n({ id: "s1", kind: "sensor", role: "input" }),
        n({ id: "s2", kind: "start-values", role: "input" }),
        ...Array.from({ length: 6 }, (_, i) => n({ id: `b${i}`, kind: "collapsed" })),
        n({ id: "a1", kind: "actuator", role: "output" }),
        n({ id: "a2", kind: "actuator", role: "output" }),
        n({ id: "a3", kind: "collapsed", role: "output" }),
      ],
      edges: [
        e("s1", "b0", { kinds: ["data"] }),
        ...Array.from({ length: 5 }, (_, i) => e(`b${i}`, `b${i + 1}`, { kinds: ["data"] })),
        e("b5", "a1", { kinds: ["data"] }),
        e("b5", "a2", { kinds: ["data"] }),
        e("b5", "a3", { kinds: ["data"] }),
        e("b3", "b1", { kinds: ["data"] }),
      ],
    };
    for (const fn of [...press.functions, SYNTH, wide]) {
      expect(outside(fn), fn.id).toEqual([]);
    }
  });

  it("renders every node inside the SVG viewBox and scales the SVG to its frame", async () => {
    const fn = pressFn("SF-03");
    const { container } = renderPage(fn);
    const svg = (await screen.findByTestId("trace-svg")) as unknown as SVGSVGElement;
    const [, , w, h] = (svg.getAttribute("viewBox") ?? "").split(" ").map(Number) as [
      number,
      number,
      number,
      number,
    ];
    const nodes = [...container.querySelectorAll("svg [data-node-id]")];
    expect(nodes.length).toBe(fn.nodes.length);
    for (const g of nodes) {
      const m = /translate\(([-\d.]+),([-\d.]+)\)/.exec(g.getAttribute("transform") ?? "");
      const x = Number(m?.[1]);
      const y = Number(m?.[2]);
      const id = g.getAttribute("data-node-id");
      expect(x - BLEED.left, `${id} left`).toBeGreaterThanOrEqual(0);
      expect(y - BLEED.top, `${id} top`).toBeGreaterThanOrEqual(0);
      expect(x + NODE_W + BLEED.right, `${id} right`).toBeLessThanOrEqual(w);
      expect(y + NODE_H + BLEED.bottom, `${id} bottom`).toBeLessThanOrEqual(h);
    }
    // The drawing fits the frame width down to MIN_SCALE instead of being cut off at the
    // frame's right edge (trace.css: width 100%, height auto).
    expect(svg.style.maxWidth).toBe(`${w}px`);
    expect(svg.style.minWidth).toBe(`${Math.ceil(w * MIN_SCALE)}px`);
  });
});

describe("TracePage", () => {
  it("lists every graph node and edge in the table view (NFR-060)", async () => {
    for (const fn of [SYNTH, pressFn("SF-03"), pressFn("SF-01")]) {
      const { svgNodes, svgEdges, nodeRows, edgeRows } = await graphAndTable(fn);
      expect(svgNodes).toHaveLength(fn.nodes.length);
      expect(svgEdges).toHaveLength(fn.edges.length);
      expect([...nodeRows].sort()).toEqual([...svgNodes].sort());
      expect([...edgeRows].sort()).toEqual([...svgEdges].sort());
      cleanup();
    }
  });

  it("states impact in words and line style, not colour alone", async () => {
    const { container } = renderPage(SYNTH);
    await screen.findByTestId("trace-svg");
    const node = (id: string) =>
      container.querySelector(`svg [data-node-id="${id}"]`) as SVGGElement;
    expect(node("unit:A").getAttribute("aria-label")).toBe(
      "Prep, Standard block, Affected, on the change path, step 1, changed",
    );
    const text = (id: string) =>
      container.querySelector(`svg [data-label-for="${id}"]`)?.textContent ?? "";
    expect(text("unit:A")).toBe("~ PrepStandard block▲ Affected1");
    expect(text("unit:F")).toBe("TwoHandF-block▲ unchanged · affectedF2");
    expect(text("unit:P")).toBe("VendorProtected block? Unknown");
    // The visible lines are the start of the name (WCAG 2.5.3).
    expect(node("unit:F").getAttribute("aria-label")).toMatch(
      /^TwoHand, F-block, unchanged · affected, Affected, on the change path, step 2/,
    );
    expect(node("unit:P").getAttribute("aria-label")).toContain("Protected block, Unknown");
    expect(node("unit:F").getAttribute("aria-label")).toContain("unchanged · affected");
    expect(node("collapsed:unit:B1").getAttribute("aria-label")).toContain("3 elements");
    expect(node("in:a").getAttribute("aria-label")).toContain("Not on a change path");
    const edge = (from: string, to: string) =>
      container.querySelector(`svg [data-edge="${from}→${to}"]`) as SVGPathElement;
    expect(edge("unit:P", "unit:F").getAttribute("class")).toContain("lp-trace-edge--unknown");
    expect(edge("unit:F", "out:q").getAttribute("class")).toContain("lp-trace-edge--affected");
    expect(container.querySelector("svg")?.textContent).toContain("? Unknown");
    // Table: the same words.
    fireEvent.click(screen.getByRole("button", { name: "Table" }));
    const row = container.querySelector('tr[data-node-id="unit:P"]') as HTMLElement;
    expect(row.textContent).toContain("Unknown");
    expect(row.textContent).toContain("know-how protection");
  });

  it("has one tab stop and arrow-key navigation between nodes", async () => {
    const { container } = renderPage(SYNTH);
    await screen.findByTestId("trace-svg");
    const stops = container.querySelectorAll('svg [tabindex="0"]');
    expect(stops).toHaveLength(1);
    // The first stop is the first step of the change path.
    expect(stops[0]?.getAttribute("data-node-id")).toBe("unit:A");
    const a = stops[0] as SVGGElement;
    a.focus();
    fireEvent.keyDown(a, { key: "ArrowRight" });
    // Focus moves in an effect after the re-render (TraceGraph): wait for it, so a loaded
    // machine running the suite in parallel cannot read the old focus.
    await waitFor(() => {
      const id = document.activeElement?.getAttribute("data-node-id");
      expect(id).toBeTruthy();
      expect(id).not.toBe("unit:A");
    });
    const now = document.activeElement;
    expect(container.querySelectorAll('svg [tabindex="0"]')).toHaveLength(1);
    fireEvent.keyDown(now as Element, { key: "Enter" });
    const details = screen.getByRole("region", { name: "Element details" });
    const shownName = within(details).getAllByRole("definition")[0]?.textContent ?? "";
    expect(shownName).not.toBe("");
    expect(now?.getAttribute("aria-label")?.startsWith(`${shownName}, `)).toBe(true);
    expect(now?.getAttribute("aria-pressed")).toBe("true");
  });

  it("switches between graph and table with X", async () => {
    renderPage(SYNTH);
    await screen.findByTestId("trace-svg");
    act(() => {
      fireEvent.keyDown(document.body, { key: "x" });
    });
    expect(screen.getByTestId("trace-node-table")).toBeDefined();
    expect(screen.queryByTestId("trace-svg")).toBeNull();
    act(() => {
      fireEvent.keyDown(document.body, { key: "X" });
    });
    expect(await screen.findByTestId("trace-svg")).toBeDefined();
  });

  it("shows the change path and the unchanged blocks on it", async () => {
    renderPage(pressFn("SF-03"), "de");
    await screen.findByTestId("trace-svg");
    const path = screen.getByRole("region", { name: "Änderungspfad" });
    expect(
      within(path)
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual([
      "SafetyMain 1 Nachweiszeile",
      '"SafeData".out ergänzt: vom letzten Element geschrieben',
    ]);
    expect(
      screen.getByRole("region", { name: "Unveränderte Bausteine auf einem Änderungspfad" }),
    ).toBeDefined();
  });

  it("reports results without graphs in words", async () => {
    renderPage(null, "en", "trace.not-available");
    expect(
      await screen.findByText(
        "This analysis has no traceability graphs. Run the analysis again to compute them.",
      ),
    ).toBeDefined();
  });

  it("has an error message for every trace error code in every locale", () => {
    for (const locale of SUPPORTED_LOCALES) {
      for (const id of ["error-trace-not-available", "error-trace-function-not-found"]) {
        expect(FTL_SOURCES[locale]).toContain(`\n${id} = `);
      }
    }
  });
});

describe("AnalysisPage link", () => {
  it("links every safety function to its graph", async () => {
    const stub = fetchStub({
      "GET /api/v1/projects/P-0001/analyses/CA-0001": { status: 200, body: analysisDetail() },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    render(
      <LocalizationProvider l10n={createLocalization("en")}>
        <AnalysisPage pid="P-0001" aid="CA-0001" />
      </LocalizationProvider>,
    );
    const link = await screen.findByRole("link", { name: "Traceability graph of SF-03" });
    expect(link.getAttribute("href")).toBe("#/projects/P-0001/analyses/CA-0001/trace/SF-03");
    expect(screen.getAllByRole("link", { name: /^Traceability graph of / })).toHaveLength(4);
  });
});
