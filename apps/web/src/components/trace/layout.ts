// Deterministic layered layout of a traceability graph (ADR-0039, apps/web/DESIGN_NOTES.md
// W-TRACE). Pure function of the graph: same nodes and edges (in the server's order) give the
// same positions. Columns: sources (role input) left, program blocks in longest-path layers
// of their data connections, actuators (role output) right (DESIGN_SYSTEM §7.3).
import type { TraceEdge, TraceNode } from "../../api/trace";

export const NODE_W = 184;
export const NODE_H = 64;
export const COL_GAP = 96;
export const ROW_GAP = 28;
export const MARGIN = 20;
export const HEADER = 32;
/**
 * Smallest scale the graph is drawn at to fit the width of its frame. The SVG scales down
 * to its frame (so the actuator column is not cut off at the right edge); below this scale
 * (11 px text would fall under about 9 px) the frame scrolls instead (ADR-0039 follow-up).
 */
export const MIN_SCALE = 0.8;

export type PlacedNode = {
  node: TraceNode;
  /** Position in the server's node list (stable key for DOM ids). */
  index: number;
  col: number;
  row: number;
  x: number;
  y: number;
};

export type PlacedEdge = {
  edge: TraceEdge;
  index: number;
  /** SVG path data. */
  d: string;
  /** Label anchor (middle of the curve). */
  lx: number;
  ly: number;
  /** Drawn right to left or within a column (a loop below the nodes). */
  back: boolean;
};

export type ColumnHead = { x: number; role: "input" | "logic" | "output" };

export type Layout = {
  nodes: PlacedNode[];
  edges: PlacedEdge[];
  byId: Map<string, PlacedNode>;
  /** Node ids per column, top to bottom. */
  columns: string[][];
  heads: ColumnHead[];
  width: number;
  height: number;
};

/** Edges that carry data (not only a call); they define the layers. */
function isData(e: TraceEdge): boolean {
  return e.kinds.length > 0;
}

/** Longest-path layers of the logic nodes over their data edges, back edges removed by DFS. */
function logicLayers(logic: TraceNode[], edges: TraceEdge[]): Map<string, number> {
  const order = new Map(logic.map((n, i) => [n.id, i]));
  const succ = new Map<string, string[]>(logic.map((n) => [n.id, []]));
  for (const e of edges) {
    if (!isData(e) || e.from === e.to) continue;
    if (order.has(e.from) && order.has(e.to)) succ.get(e.from)?.push(e.to);
  }
  for (const list of succ.values()) {
    list.sort((a, b) => (order.get(a) ?? 0) - (order.get(b) ?? 0));
  }
  // DFS in server order; an edge to a node on the stack is a back edge (ignored).
  const state = new Map<string, 1 | 2>();
  const post: string[] = [];
  const forward = new Map<string, string[]>(logic.map((n) => [n.id, []]));
  for (const root of logic) {
    if (state.has(root.id)) continue;
    const stack: { id: string; next: number }[] = [{ id: root.id, next: 0 }];
    state.set(root.id, 1);
    while (stack.length > 0) {
      const top = stack[stack.length - 1] as { id: string; next: number };
      const out = succ.get(top.id) ?? [];
      if (top.next < out.length) {
        const to = out[top.next] as string;
        top.next += 1;
        const s = state.get(to);
        if (s === 1) continue;
        forward.get(top.id)?.push(to);
        if (s === undefined) {
          state.set(to, 1);
          stack.push({ id: to, next: 0 });
        }
      } else {
        state.set(top.id, 2);
        post.push(top.id);
        stack.pop();
      }
    }
  }
  const layer = new Map<string, number>(logic.map((n) => [n.id, 0]));
  for (const id of [...post].reverse()) {
    const l = layer.get(id) ?? 0;
    for (const to of forward.get(id) ?? []) {
      if ((layer.get(to) ?? 0) < l + 1) layer.set(to, l + 1);
    }
  }
  return layer;
}

function columnOf(n: TraceNode, layers: Map<string, number>, logicCols: number): number {
  if (n.role === "input") return 0;
  if (n.role === "output") return logicCols + 1;
  return 1 + (layers.get(n.id) ?? 0);
}

function cubicMid(p: number[]): [number, number] {
  const [x0, y0, x1, y1, x2, y2, x3, y3] = p as [
    number,
    number,
    number,
    number,
    number,
    number,
    number,
    number,
  ];
  return [(x0 + 3 * x1 + 3 * x2 + x3) / 8, (y0 + 3 * y1 + 3 * y2 + y3) / 8];
}

/** Lays out a graph. Nodes of unknown role are drawn with the program blocks. */
export function layout(nodes: TraceNode[], edges: TraceEdge[]): Layout {
  const logic = nodes.filter((n) => n.role !== "input" && n.role !== "output");
  const layers = logicLayers(logic, edges);
  const logicCols = Math.max(1, ...[...layers.values()].map((l) => l + 1));
  const colCount = logicCols + 2;
  const index = new Map(nodes.map((n, i) => [n.id, i]));
  const col = new Map(nodes.map((n) => [n.id, columnOf(n, layers, logicCols)]));
  const columns: string[][] = Array.from({ length: colCount }, () => []);
  for (const n of nodes) columns[col.get(n.id) ?? 1]?.push(n.id);

  // Order within columns: barycentre of the neighbours in earlier columns (left to right),
  // then of the sources by their successors; ties keep the server order.
  const preds = new Map<string, string[]>(nodes.map((n) => [n.id, []]));
  const succs = new Map<string, string[]>(nodes.map((n) => [n.id, []]));
  for (const e of edges) {
    if (!index.has(e.from) || !index.has(e.to) || e.from === e.to) continue;
    preds.get(e.to)?.push(e.from);
    succs.get(e.from)?.push(e.to);
  }
  const row = new Map<string, number>();
  const assign = (ids: string[]) => {
    ids.forEach((id, r) => {
      row.set(id, r);
    });
  };
  const sortBy = (ids: string[], neigh: Map<string, string[]>, side: (c: number) => boolean) => {
    const key = (id: string) => {
      const rs = (neigh.get(id) ?? [])
        .filter((o) => side(col.get(o) ?? 0) && row.has(o))
        .map((o) => row.get(o) as number);
      return rs.length === 0 ? Number.POSITIVE_INFINITY : rs.reduce((a, b) => a + b, 0) / rs.length;
    };
    const keyed = ids.map((id) => ({ id, k: key(id), i: index.get(id) ?? 0 }));
    keyed.sort((a, b) => (a.k === b.k ? a.i - b.i : a.k < b.k ? -1 : 1));
    return keyed.map((x) => x.id);
  };
  assign(columns[0] ?? []);
  for (let c = 1; c < colCount; c++) {
    const sorted = sortBy(columns[c] ?? [], preds, (oc) => oc < c);
    columns[c] = sorted;
    assign(sorted);
  }
  const sources = sortBy(columns[0] ?? [], succs, (oc) => oc > 0);
  columns[0] = sources;
  assign(sources);

  const colX = (c: number) => MARGIN + c * (NODE_W + COL_GAP);
  const rowY = (r: number) => MARGIN + HEADER + r * (NODE_H + ROW_GAP);
  const placed: PlacedNode[] = [];
  columns.forEach((ids, c) => {
    ids.forEach((id, r) => {
      const i = index.get(id) as number;
      placed.push({
        node: nodes[i] as TraceNode,
        index: i,
        col: c,
        row: r,
        x: colX(c),
        y: rowY(r),
      });
    });
  });
  const byId = new Map(placed.map((p) => [p.node.id, p]));
  const maxRows = Math.max(1, ...columns.map((c) => c.length));
  const bottom = rowY(maxRows) - ROW_GAP;

  const placedEdges: PlacedEdge[] = [];
  edges.forEach((e, i) => {
    const a = byId.get(e.from);
    const b = byId.get(e.to);
    if (a === undefined || b === undefined) return;
    if (b.col > a.col) {
      const x0 = a.x + NODE_W;
      const y0 = a.y + NODE_H / 2;
      const x3 = b.x;
      const y3 = b.y + NODE_H / 2;
      const dx = (x3 - x0) / 2;
      const p = [x0, y0, x0 + dx, y0, x3 - dx, y3, x3, y3];
      const [lx, ly] = cubicMid(p);
      placedEdges.push({
        edge: e,
        index: i,
        d: `M${x0} ${y0} C${p[2]} ${p[3]} ${p[4]} ${p[5]} ${x3} ${y3}`,
        lx,
        ly,
        back: false,
      });
    } else {
      // Right to left or in one column: a loop below both nodes, bottom centre to bottom centre.
      const x0 = a.x + NODE_W / 2 + 12;
      const y0 = a.y + NODE_H;
      const x3 = b.x + NODE_W / 2 - 12;
      const y3 = b.y + NODE_H;
      const low = Math.max(y0, y3) + ROW_GAP * 0.8;
      const p = [x0, y0, x0, low, x3, low, x3, y3];
      const [lx, ly] = cubicMid(p);
      placedEdges.push({
        edge: e,
        index: i,
        d: `M${x0} ${y0} C${x0} ${low} ${x3} ${low} ${x3} ${y3}`,
        lx,
        ly,
        back: true,
      });
    }
  });

  const heads: ColumnHead[] = Array.from({ length: colCount }, (_, c) => ({
    x: colX(c),
    role: c === 0 ? "input" : c === colCount - 1 ? "output" : "logic",
  }));
  return {
    nodes: placed,
    edges: placedEdges,
    byId,
    columns,
    heads,
    width: colX(colCount) - COL_GAP + MARGIN,
    height: bottom + MARGIN + ROW_GAP,
  };
}

export type Move = "up" | "down" | "left" | "right" | "first" | "last";

/**
 * Keyboard navigation between nodes: up/down within a column, left/right to the nearest
 * node (by row) of the previous/next non-empty column, preferring a connected one.
 */
export function neighbour(l: Layout, id: string, move: Move): string {
  const order = l.columns.flat();
  if (order.length === 0) return id;
  if (move === "first") return order[0] as string;
  if (move === "last") return order[order.length - 1] as string;
  const p = l.byId.get(id);
  if (p === undefined) return order[0] as string;
  const col = l.columns[p.col] ?? [];
  if (move === "up") return col[Math.max(0, p.row - 1)] ?? id;
  if (move === "down") return col[Math.min(col.length - 1, p.row + 1)] ?? id;
  const step = move === "right" ? 1 : -1;
  for (let c = p.col + step; c >= 0 && c < l.columns.length; c += step) {
    const ids = l.columns[c] ?? [];
    if (ids.length === 0) continue;
    const linked = new Set(
      l.edges
        .filter((e) => (step > 0 ? e.edge.from === id : e.edge.to === id))
        .map((e) => (step > 0 ? e.edge.to : e.edge.from)),
    );
    const pool = ids.some((x) => linked.has(x)) ? ids.filter((x) => linked.has(x)) : ids;
    let best = pool[0] as string;
    let dist = Number.POSITIVE_INFINITY;
    for (const x of pool) {
      const d = Math.abs((l.byId.get(x)?.row ?? 0) - p.row);
      if (d < dist) {
        dist = d;
        best = x;
      }
    }
    return best;
  }
  return id;
}
