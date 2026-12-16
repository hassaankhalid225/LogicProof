import { type KeyboardEvent, useEffect, useId, useRef } from "react";
import { type FunctionTrace, impactOf, type TraceNode } from "../../api/trace";
import { useT } from "../../i18n/useT";
import { type Layout, MIN_SCALE, type Move, NODE_H, NODE_W, neighbour } from "./layout";
import {
  columnText,
  IMPACT_GLYPH,
  impactLine,
  impactText,
  kindText,
  nodeAria,
  nodeName,
} from "./text";

const MAX_LABEL = 22;

function clip(s: string): string {
  return s.length > MAX_LABEL ? `${s.slice(0, MAX_LABEL - 1)}…` : s;
}

const KEYS: Record<string, Move> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  Home: "first",
  End: "last",
};

/** DOM id of a node (server ids contain quotes and braces). */
export function nodeDomId(prefix: string, index: number): string {
  return `${prefix}-n${index}`;
}

/** The outline of a node by kind (DESIGN_SYSTEM §7.3 shapes). */
function Shape({ node, hatch }: { node: TraceNode; hatch: string }) {
  const impact = impactOf(node.impact);
  const cls = `lp-trace-shape lp-trace-shape--${impact}`;
  const fill = impact === "unknown" ? `url(#${hatch})` : undefined;
  switch (node.kind) {
    case "sensor":
      return <rect className={cls} width={NODE_W} height={NODE_H} rx={NODE_H / 2} fill={fill} />;
    case "actuator":
      return (
        <polygon
          className={cls}
          points={`0,0 ${NODE_W - 16},0 ${NODE_W},${NODE_H / 2} ${NODE_W - 16},${NODE_H} 0,${NODE_H}`}
          fill={fill}
        />
      );
    case "external-write":
    case "start-values":
    case "clock":
    case "undefined-values":
      return (
        <rect
          className={`${cls} lp-trace-shape--source`}
          width={NODE_W}
          height={NODE_H}
          rx={10}
          fill={fill}
        />
      );
    case "opaque-block":
    case "unknown-code":
      return (
        <rect
          className={`${cls} lp-trace-shape--opaque`}
          width={NODE_W}
          height={NODE_H}
          rx={4}
          fill={`url(#${hatch})`}
        />
      );
    case "collapsed":
      return (
        <>
          <rect className={cls} x={8} y={-8} width={NODE_W} height={NODE_H} rx={4} />
          <rect className={cls} x={4} y={-4} width={NODE_W} height={NODE_H} rx={4} />
          <rect className={cls} width={NODE_W} height={NODE_H} rx={4} fill={fill} />
        </>
      );
    case "f-block":
      return (
        <>
          <rect className={cls} width={NODE_W} height={NODE_H} rx={4} fill={fill} />
          <rect
            className="lp-trace-shape lp-trace-shape--inner"
            x={4}
            y={4}
            width={NODE_W - 8}
            height={NODE_H - 8}
            rx={2}
          />
        </>
      );
    default:
      return <rect className={cls} width={NODE_W} height={NODE_H} rx={4} fill={fill} />;
  }
}

/** A small padlock (protected content). */
function Lock() {
  return (
    <g className="lp-trace-lock" transform={`translate(${NODE_W - 22},8)`}>
      <path d="M3 7 V4.5 a4 4 0 0 1 8 0 V7" />
      <rect x={1} y={7} width={12} height={9} rx={1.5} />
    </g>
  );
}

type Props = {
  fn: FunctionTrace;
  layout: Layout;
  steps: Map<string, number[]>;
  /** Id of the node that has the roving tab stop. */
  active: string;
  onActive: (id: string) => void;
  selected: string | null;
  onSelect: (id: string) => void;
};

/**
 * The graph as SVG (FR-055). Every node is a button with an accessible name that states its
 * name, kind, impact and marks; arrow keys move between nodes (one tab stop, roving), Enter or
 * Space selects. Impact is shown by line style, glyph and text, never by colour alone
 * (NFR-060, WCAG 1.4.1). Connections are drawn only; the table view and the details list them.
 */
export function TraceGraph({ fn, layout, steps, active, onActive, selected, onSelect }: Props) {
  const t = useT();
  const prefix = useId().replace(/[^A-Za-z0-9_-]/g, "");
  const hatch = `${prefix}-hatch`;
  const arrow = (impact: string) => `${prefix}-arrow-${impactOf(impact)}`;
  const moved = useRef(false);

  useEffect(() => {
    if (!moved.current) return;
    moved.current = false;
    const p = layout.byId.get(active);
    if (p !== undefined) document.getElementById(nodeDomId(prefix, p.index))?.focus();
  }, [active, layout, prefix]);

  function onKey(e: KeyboardEvent<SVGGElement>, id: string) {
    const move = KEYS[e.key];
    if (move !== undefined) {
      e.preventDefault();
      moved.current = true;
      onActive(neighbour(layout, id, move));
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onSelect(id);
    }
  }

  const firstLogic = layout.heads.findIndex((h) => h.role === "logic");
  return (
    // biome-ignore lint/a11y/useSemanticElements: an SVG drawing cannot be a fieldset; role group names it
    <svg
      className="lp-trace-svg"
      role="group"
      aria-label={t("trace-graph-label", {
        sf: fn.id,
        nodes: fn.nodes.length,
        edges: fn.edges.length,
      })}
      width={layout.width}
      height={layout.height}
      viewBox={`0 0 ${layout.width} ${layout.height}`}
      // Scales down to the frame width (CSS width: 100%, height: auto), never above its
      // natural size and never below MIN_SCALE (then the frame scrolls). CSSOM styles, not a
      // style attribute in markup, so the server's CSP (style-src 'self') allows them.
      style={{
        maxWidth: `${layout.width}px`,
        minWidth: `${Math.ceil(layout.width * MIN_SCALE)}px`,
      }}
      data-testid="trace-svg"
    >
      <defs>
        <pattern
          id={hatch}
          width={8}
          height={8}
          patternUnits="userSpaceOnUse"
          patternTransform="rotate(45)"
        >
          <rect className="lp-trace-hatch-bg" width={8} height={8} />
          <rect className="lp-trace-hatch-fg" width={4} height={8} />
        </pattern>
        {(["affected", "unknown", "none"] as const).map((i) => (
          <marker
            key={i}
            id={`${prefix}-arrow-${i}`}
            className={`lp-trace-arrow lp-trace-arrow--${i}`}
            viewBox="0 0 10 10"
            refX={9}
            refY={5}
            markerWidth={i === "none" ? 7 : 5}
            markerHeight={i === "none" ? 7 : 5}
            orient="auto-start-reverse"
          >
            <path d="M0 0 L10 5 L0 10 z" />
          </marker>
        ))}
      </defs>
      {/* biome-ignore lint/a11y/noAriaHiddenOnFocusable: decoration only, nothing in it is focusable; the table and the node names carry this */}
      <g aria-hidden="true">
        {layout.heads.map((h, c) =>
          h.role !== "logic" || c === firstLogic ? (
            // biome-ignore lint/suspicious/noArrayIndexKey: columns are positional
            <text key={c} className="lp-trace-colhead" x={h.x} y={20}>
              {columnText(t, h.role)}
            </text>
          ) : null,
        )}
        {layout.edges.map((pe) => {
          const e = pe.edge;
          const impact = impactOf(e.impact);
          const callOnly = e.call && e.kinds.length === 0;
          return (
            <path
              key={`e${pe.index}`}
              className={`lp-trace-edge lp-trace-edge--${impact}${e.on_path ? " lp-trace-edge--path" : ""}${callOnly ? " lp-trace-edge--call" : ""}`}
              d={pe.d}
              markerEnd={`url(#${arrow(e.impact)})`}
              data-edge={`${e.from}→${e.to}`}
            />
          );
        })}
        {layout.edges.map((pe) => {
          const e = pe.edge;
          const impact = impactOf(e.impact);
          const parts: string[] = [];
          if (impact !== "none") parts.push(`${IMPACT_GLYPH[impact]} ${impactText(t, impact)}`);
          if (e.call) parts.push(t("trace-call"));
          if (parts.length === 0) return null;
          const text = parts.join(" · ");
          const w = text.length * 6.4 + 10;
          return (
            <g
              key={`l${pe.index}`}
              className={`lp-trace-elabel lp-trace-elabel--${impact}`}
              transform={`translate(${pe.lx - w / 2},${pe.ly - 9})`}
            >
              <rect width={w} height={18} rx={3} />
              <text x={5} y={13}>
                {text}
              </text>
            </g>
          );
        })}
      </g>
      {layout.nodes.map((p) => {
        const n = p.node;
        const impact = impactOf(n.impact);
        const st = steps.get(n.id);
        const changed = n.changes.length > 0;
        // Third line: the impact in words (an unchanged block on a change path says so).
        return (
          // biome-ignore lint/a11y/useSemanticElements: an SVG node cannot be an HTML button
          <g
            key={n.id}
            id={nodeDomId(prefix, p.index)}
            className={`lp-trace-node lp-trace-node--${impact}${n.on_path ? " lp-trace-node--path" : ""}${changed ? " lp-trace-node--changed" : ""}${selected === n.id ? " lp-trace-node--selected" : ""}`}
            transform={`translate(${p.x},${p.y})`}
            role="button"
            tabIndex={active === n.id ? 0 : -1}
            aria-label={nodeAria(t, n, st)}
            aria-pressed={selected === n.id}
            data-node-id={n.id}
            onKeyDown={(e) => onKey(e, n.id)}
            onClick={() => {
              onActive(n.id);
              onSelect(n.id);
            }}
            onFocus={() => {
              if (active !== n.id) onActive(n.id);
            }}
          >
            <rect
              className="lp-trace-focus"
              x={-6}
              y={-6}
              width={NODE_W + 12}
              height={NODE_H + 12}
              rx={8}
            />
            <Shape node={n} hatch={hatch} />
            {changed && (
              <rect
                className="lp-trace-changed"
                x={-3}
                y={-3}
                width={NODE_W + 6}
                height={NODE_H + 6}
                rx={6}
              />
            )}
            {(n.kind === "opaque-block" || n.kind === "unknown-code") && <Lock />}
          </g>
        );
      })}
      {/* Text and badges of the nodes: drawn over the buttons, hidden from the accessibility
          tree and from the pointer; each button's name starts with these lines in this order
          (WCAG 2.5.3) and states the badges in words. */}
      {/* biome-ignore lint/a11y/noAriaHiddenOnFocusable: text only, nothing in it is focusable */}
      <g aria-hidden="true" className="lp-trace-text">
        {layout.nodes.map((p) => {
          const n = p.node;
          const st = steps.get(n.id);
          const impact = impactOf(n.impact);
          const line = impactLine(t, n);
          const name = clip(nodeName(t, n));
          const x = n.kind === "sensor" ? 20 : 12;
          return (
            <g
              key={n.id}
              transform={`translate(${p.x},${p.y})`}
              className={
                impact === "unknown" || n.kind === "opaque-block" || n.kind === "unknown-code"
                  ? "lp-trace-plate"
                  : undefined
              }
              data-label-for={n.id}
            >
              <text className="lp-trace-label" x={x} y={22}>
                {n.changes.length > 0 ? `~ ${name}` : name}
              </text>
              <text className="lp-trace-kind" x={x} y={39}>
                {kindText(t, n.kind)}
              </text>
              {line.text !== "" && (
                <text className={`lp-trace-impact lp-trace-impact--${impact}`} x={x} y={56}>
                  {`${line.glyph} ${line.text}`}
                </text>
              )}
              {n.kind === "f-block" && (
                <text className="lp-trace-fbadge" x={NODE_W - 18} y={20}>
                  F
                </text>
              )}
              {st !== undefined && (
                <g className="lp-trace-step">
                  <circle r={12} />
                  <text x={0} y={4} textAnchor="middle">
                    {st.join(",")}
                  </text>
                </g>
              )}
            </g>
          );
        })}
      </g>
    </svg>
  );
}
