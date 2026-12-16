import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { ApiError } from "../api/client";
import {
  fetchTrace,
  impactOf,
  type TracePath,
  type TraceResponse,
  type TraceTruncated,
} from "../api/trace";
import { Hash, VerdictBadge } from "../components/Badges";
import { Banner } from "../components/Banner";
import { layout as computeLayout, type Layout } from "../components/trace/layout";
import { TraceGraph } from "../components/trace/TraceGraph";
import { TraceTable } from "../components/trace/TraceTable";
import {
  basisText,
  columnText,
  edgeHow,
  IMPACT_GLYPH,
  impactText,
  kindText,
  nodeFlags,
  nodeName,
  pathSteps,
  versionsText,
} from "../components/trace/text";
import type { Translate } from "../i18n";
import { useErrorText, useT } from "../i18n/useT";
import { href } from "../router";
import "../styles/trace.css";

type View = "graph" | "table";

/**
 * A large graph is shown in part (ADR-0045): say how much, what is not shown by impact state,
 * and where the whole graph is. Shown above both views, in words (never silent).
 */
function TruncatedNote({ tr, t }: { tr: TraceTruncated; t: Translate }) {
  return (
    <div data-testid="trace-truncated">
      <Banner
        kind="warning"
        title={t("trace-truncated", {
          shown: tr.nodes_shown,
          total: tr.nodes_total,
          eshown: tr.edges_shown,
          etotal: tr.edges_total,
        })}
      >
        <p>
          {t("trace-truncated-hidden", {
            affected: tr.hidden_nodes.affected,
            unknown: tr.hidden_nodes.unknown,
            none: tr.hidden_nodes.none,
          })}
        </p>
        <p>
          {t("trace-truncated-hidden-edges", {
            affected: tr.hidden_edges.affected,
            unknown: tr.hidden_edges.unknown,
            none: tr.hidden_edges.none,
          })}
        </p>
        <p>{t("trace-truncated-kept")}</p>
      </Banner>
    </div>
  );
}

/** `x` toggles the view unless the user is typing (DESIGN_SYSTEM §7.3). */
function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target.isContentEditable ||
    target.tagName === "INPUT" ||
    target.tagName === "TEXTAREA" ||
    target.tagName === "SELECT"
  );
}

/** Traceability graph of one safety function (FR-055, F-044; ADR-0039). */
export function TracePage({ pid, aid, sf }: { pid: string; aid: string; sf: string }) {
  const t = useT();
  const errorText = useErrorText();
  const [data, setData] = useState<TraceResponse | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [view, setView] = useState<View>("graph");
  const [active, setActive] = useState<string>("");
  const [selected, setSelected] = useState<string | null>(null);
  const toggles = useRef<Record<View, HTMLButtonElement | null>>({ graph: null, table: null });

  useEffect(() => {
    fetchTrace(pid, aid, sf)
      .then(setData)
      .catch((e: unknown) =>
        setError(errorText(e instanceof ApiError ? e.code : "server.internal")),
      );
  }, [pid, aid, sf, errorText]);

  useEffect(() => {
    document.title = `${t("trace-title", { sf })} · ${aid} · LogicProof`;
  }, [t, sf, aid]);

  const fn = data?.function;
  const lay: Layout | null = useMemo(
    () => (fn === undefined ? null : computeLayout(fn.nodes, fn.edges)),
    [fn],
  );
  const steps = useMemo(() => pathSteps(fn?.path?.steps), [fn]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "x" && e.key !== "X") return;
      if (e.ctrlKey || e.metaKey || e.altKey || isTyping(e.target)) return;
      e.preventDefault();
      setView((v) => {
        const next = v === "graph" ? "table" : "graph";
        // The focused node may disappear with the graph: keep focus on the view switch.
        window.setTimeout(() => toggles.current[next]?.focus(), 0);
        return next;
      });
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  const back = (
    <p>
      <a href={href({ name: "analysis", pid, aid })}>{t("trace-back")}</a>
    </p>
  );
  if (error !== null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1}>
        <h2>{t("trace-title", { sf })}</h2>
        <Banner kind="danger" title={error} live />
        {back}
      </main>
    );
  }
  if (data === null || fn === undefined || lay === null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1} aria-busy="true">
        <h2>{t("trace-loading")}</h2>
      </main>
    );
  }

  const sel = selected === null ? undefined : lay.byId.get(selected)?.node;
  // The tab stop: the element last moved to, else the first step of the change path, else
  // the first element.
  const first = fn.path?.steps[0]?.node;
  const tabStop = lay.byId.has(active)
    ? active
    : first !== undefined && lay.byId.has(first)
      ? first
      : (lay.columns.flat()[0] ?? "");
  const name = (id: string) => {
    const p = lay.byId.get(id);
    return p === undefined ? id : nodeName(t, p.node);
  };

  return (
    <main className="lp-main lp-main--wide lp-trace" id="main" tabIndex={-1}>
      <nav aria-label={t("breadcrumb-label")} className="lp-breadcrumb">
        <ol>
          <li>
            <a href={href({ name: "projects" })}>{t("projects-heading")}</a>
          </li>
          <li>
            <a href={href({ name: "project", pid })}>{pid}</a>
          </li>
          <li>
            <a href={href({ name: "analysis", pid, aid })}>{aid}</a>
          </li>
          <li aria-current="page">{t("trace-title", { sf })}</li>
        </ol>
      </nav>
      <header className="lp-record-head">
        <h2>{t("trace-heading", { sf: fn.id, name: fn.name })}</h2>
        <VerdictBadge verdict={fn.verdict} />
      </header>
      <p>
        <span className="lp-chip lp-chip--rule">{t("rule-label", { rule: fn.rule })}</span>{" "}
        <span className="lp-muted">{t("sf-engine-reason")} </span>
        <span lang="en">{fn.reason}</span>
      </p>
      <p>{t("trace-intro")}</p>

      <section aria-labelledby="trace-legend" className="lp-trace-legend">
        <h3 id="trace-legend">{t("trace-legend")}</h3>
        <ul className="lp-list">
          {[
            "sensor",
            "block",
            "opaque",
            "source",
            "collapsed",
            "actuator",
            "affected",
            "unknown",
            "none",
            "step",
            "changed",
          ].map((k) => (
            <li key={k} className={`lp-trace-legend__item lp-trace-legend__item--${k}`}>
              <span className="lp-trace-legend__sample" aria-hidden="true" />
              {t(`trace-legend-${k}`)}
            </li>
          ))}
        </ul>
      </section>

      <div className="lp-trace-toolbar">
        <fieldset className="lp-segmented">
          <legend>{t("trace-view")}</legend>
          {(["graph", "table"] as const).map((v) => (
            <button
              key={v}
              ref={(el) => {
                toggles.current[v] = el;
              }}
              type="button"
              className="lp-button"
              aria-pressed={view === v}
              onClick={() => setView(v)}
            >
              {t(`trace-view-${v}`)}
            </button>
          ))}
        </fieldset>
        <p className="lp-muted">{t("trace-keys")}</p>
      </div>

      {data.truncated !== undefined && <TruncatedNote tr={data.truncated} t={t} />}

      {fn.nodes.length === 0 ? (
        <Banner kind="info" title={t("trace-empty", { reason: fn.notes.join("; ") || fn.rule })} />
      ) : view === "graph" ? (
        <div className="lp-trace-layout">
          <div className="lp-trace-scroll">
            <TraceGraph
              fn={fn}
              layout={lay}
              steps={steps}
              active={tabStop}
              onActive={setActive}
              selected={selected}
              onSelect={setSelected}
            />
          </div>
          <section className="lp-trace-details" aria-labelledby="trace-details" aria-live="polite">
            <h3 id="trace-details">{t("trace-details")}</h3>
            {sel === undefined ? (
              <p className="lp-muted">{t("trace-details-none")}</p>
            ) : (
              <dl className="lp-trace-dl">
                <dt>{t("trace-col-element")}</dt>
                <dd>{nodeName(t, sel)}</dd>
                <dt>{t("trace-details-kind")}</dt>
                <dd>{kindText(t, sel.kind)}</dd>
                <dt>{t("trace-details-column")}</dt>
                <dd>{columnText(t, sel.role)}</dd>
                <dt>{t("trace-details-impact")}</dt>
                <dd>
                  <span aria-hidden="true">{IMPACT_GLYPH[impactOf(sel.impact)]} </span>
                  {impactText(t, sel.impact)}
                  {sel.basis !== undefined && <> · {basisText(t, sel.basis)}</>}
                </dd>
                {nodeFlags(t, sel, steps.get(sel.id)).length > 0 && (
                  <>
                    <dt>{t("trace-col-notes")}</dt>
                    <dd>{nodeFlags(t, sel, steps.get(sel.id)).join(", ")}</dd>
                  </>
                )}
                <dt>{t("trace-versions")}</dt>
                <dd>{versionsText(t, sel.versions)}</dd>
                {sel.detail !== undefined && (
                  <>
                    <dt>{t("trace-details-detail")}</dt>
                    <dd lang="en">{sel.detail}</dd>
                  </>
                )}
                {sel.changes.length > 0 && (
                  <>
                    <dt>{t("trace-details-changes")}</dt>
                    <dd>
                      {sel.changes.map((c) => (
                        <Hash key={c} value={c} />
                      ))}
                    </dd>
                  </>
                )}
                {sel.members.length > 0 && (
                  <>
                    <dt>{t("trace-details-members")}</dt>
                    <dd>
                      <ul className="lp-list">
                        {sel.members.map((m) => (
                          <li key={m}>
                            <code className="lp-code">{m}</code>
                          </li>
                        ))}
                      </ul>
                    </dd>
                  </>
                )}
                {(["in", "out"] as const).map((dir) => {
                  const list = fn.edges.filter((e) =>
                    dir === "in" ? e.to === sel.id : e.from === sel.id,
                  );
                  if (list.length === 0) return null;
                  return (
                    <Fragment key={dir}>
                      <dt>{t(`trace-details-${dir}`)}</dt>
                      <dd>
                        <ul className="lp-list">
                          {list.map((e) => (
                            <li key={`${e.from}→${e.to}`}>
                              {name(dir === "in" ? e.from : e.to)} ({edgeHow(t, e)}) —{" "}
                              <span aria-hidden="true">{IMPACT_GLYPH[impactOf(e.impact)]} </span>
                              {impactText(t, e.impact)}
                            </li>
                          ))}
                        </ul>
                      </dd>
                    </Fragment>
                  );
                })}
              </dl>
            )}
          </section>
        </div>
      ) : (
        <TraceTable fn={fn} layout={lay} steps={steps} />
      )}

      <section aria-labelledby="trace-path">
        <h3 id="trace-path">{t("trace-path-heading")}</h3>
        {fn.path === undefined ? (
          <p>{t("trace-path-none")}</p>
        ) : (
          <PathList path={fn.path} name={name} />
        )}
      </section>

      {fn.unchanged_paths.length > 0 && (
        <section aria-labelledby="trace-unchanged">
          <h3 id="trace-unchanged">{t("trace-unchanged-heading")}</h3>
          <p>{t("trace-unchanged-intro")}</p>
          {fn.unchanged_paths.map((u) => (
            <div key={u.node} className="lp-trace-ua">
              <h4>{u.name}</h4>
              <PathList path={u.path} name={name} />
            </div>
          ))}
        </section>
      )}

      {fn.notes.length > 0 && (
        <section aria-labelledby="trace-notes">
          <h3 id="trace-notes">{t("trace-notes")}</h3>
          <ul className="lp-list">
            {fn.notes.map((n) => (
              <li key={n} lang="en">
                {n}
              </li>
            ))}
          </ul>
        </section>
      )}

      <p className="lp-muted lp-trace-hashes">
        {t("trace-hash-graph")} <Hash value={data.trace_hash} /> · {t("trace-hash-impact")}{" "}
        <Hash value={data.impact_hash} />
      </p>
      {back}
    </main>
  );
}

/** The change path as an ordered list of elements. */
function PathList({ path, name }: { path: TracePath; name: (id: string) => string }) {
  const t = useT();
  return (
    <>
      <p>
        {t("trace-path-intro", {
          version:
            path.version === "old" || path.version === "new"
              ? t(`trace-version-${path.version}`)
              : path.version,
        })}
      </p>
      <ol className="lp-trace-steps">
        {path.steps.map((s, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: steps are positional
          <li key={i}>
            {name(s.node)}{" "}
            <span className="lp-muted">
              {s.lines.length > 0
                ? t("trace-path-step-lines", { n: s.lines.length })
                : t("trace-path-step-added")}
            </span>
          </li>
        ))}
      </ol>
    </>
  );
}
