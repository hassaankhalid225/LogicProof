import { useCallback, useEffect, useMemo, useState } from "react";
import { ApiError, api, downloads } from "../api/client";
import type {
  AccountHistory,
  AnalysisDetail,
  DiffChange,
  FunctionResult,
  Incompleteness,
  Person,
} from "../api/types";
import { type Command, usePageCommands } from "../commands";
import {
  Hash,
  isVerdict,
  StatusBadge,
  VERDICT_ORDER,
  VerdictBadge,
  VerdictCountsView,
} from "../components/Badges";
import { Banner } from "../components/Banner";
import { EvidencePathView } from "../components/EvidencePath";
import { FindingsSection } from "../components/Findings";
import { LoadError, PageHeader, Skeleton } from "../components/PageHeader";
import { blockingCount, ReconciliationView } from "../components/Reconciliation";
import { ReviewPanel } from "../components/ReviewPanel";
import { SandboxView } from "../components/Sandbox";
import { TableWrap } from "../components/TableWrap";
import { Time, useFormatTime } from "../components/Time";
import { useErrorText, useT } from "../i18n/useT";
import { href } from "../router";
import { currentItem, focusItem } from "../shortcuts";

const FINDING = '[data-nav-item="finding"]';
const FUNCTION = '[data-nav-item="function"]';

/** Focuses `selector` inside the card that holds focus (`card`); false when there is none. */
function focusInCurrent(card: string, selector: string): boolean {
  const target = currentItem(card)?.querySelector<HTMLElement>(selector) ?? null;
  if (target === null) return false;
  target.scrollIntoView?.({ block: "center" });
  target.focus();
  return true;
}

/**
 * Chooses the n-th disposition of the finding that holds focus (`1`/`2`/`3`, ADR-0052). It
 * only selects the option and moves focus there; the person still saves it.
 */
function chooseOption(n: number): boolean {
  const radios = currentItem(FINDING)?.querySelectorAll<HTMLInputElement>('input[type="radio"]');
  const r = radios?.[n - 1];
  if (r === undefined || r.disabled) return false;
  r.focus();
  if (!r.checked) r.click();
  return true;
}

/** A safety function as the command palette names it. */
type FunctionRef = { id: string; name: string };

/**
 * The analysis page's commands for the shortcuts and the command palette (ADR-0052). Each
 * safety function of the result also gets a "Traceability graph of …" command (ADR-0056 §4),
 * and one opens the graph of the function that holds focus.
 */
function useAnalysisCommands(pid: string, aid: string, functions: readonly FunctionRef[]): void {
  const t = useT();
  const commands = useMemo<Command[]>(() => {
    const traceWords = t("palette-trace-words");
    const openTrace = (sf: string) => {
      window.location.hash = href({ name: "trace", pid, aid, sf });
      return true;
    };
    const go = (id: string, label: string): Command => ({
      id: `section-${id}`,
      label,
      keywords: t("palette-section-words"),
      run: () => {
        const h = document.getElementById(id);
        if (h === null) return false;
        jumpTo(id);
        return true;
      },
    });
    return [
      {
        id: "next-finding",
        label: t("kbd-next-finding"),
        action: "next-finding",
        run: () => focusItem(1, FINDING),
      },
      {
        id: "previous-finding",
        label: t("kbd-previous-finding"),
        action: "previous-finding",
        run: () => focusItem(-1, FINDING),
      },
      {
        id: "next-function",
        label: t("kbd-next-function"),
        action: "next-function",
        run: () => focusItem(1, FUNCTION),
      },
      {
        id: "previous-function",
        label: t("kbd-previous-function"),
        action: "previous-function",
        run: () => focusItem(-1, FUNCTION),
      },
      {
        id: "next-item",
        label: t("kbd-next-item"),
        action: "next-item",
        run: () => focusItem(1),
      },
      {
        id: "previous-item",
        label: t("kbd-previous-item"),
        action: "previous-item",
        run: () => focusItem(-1),
      },
      {
        id: "evidence",
        label: t("kbd-evidence"),
        action: "evidence",
        run: () => focusInCurrent(FUNCTION, '[data-shortcut="evidence"]'),
      },
      {
        id: "trace-current",
        label: t("palette-trace-current"),
        keywords: traceWords,
        run: () => {
          const sf = currentItem(FUNCTION)?.dataset.sf;
          return sf === undefined ? false : openTrace(sf);
        },
      },
      ...functions.map(
        (f): Command => ({
          id: `trace-${f.id}`,
          label: t("palette-trace-of", { sf: f.id, name: f.name }),
          keywords: traceWords,
          run: () => openTrace(f.id),
        }),
      ),
      {
        id: "comment",
        label: t("kbd-comment"),
        action: "comment",
        run: () => focusInCurrent(FINDING, '[data-shortcut="comment"]'),
      },
      ...([1, 2, 3] as const).map(
        (n): Command => ({
          id: `choice-${n}`,
          label: t(`kbd-choice-${n}`),
          action: `choice-${n}`,
          run: () => chooseOption(n),
        }),
      ),
      {
        id: "review",
        label: t("kbd-review"),
        action: "review",
        run: () => {
          if (document.getElementById("review-title") === null) return false;
          jumpTo("review-title");
          return true;
        },
      },
      go("sf-title", t("sf-heading")),
      go("findings-title", t("findings-heading")),
      go("recon-title", t("recon-heading")),
      go("rt-title", t("rt-heading")),
      go("history-title", t("history-heading")),
      {
        id: "changes",
        label: t("diff-page-open"),
        run: () => {
          window.location.hash = href({ name: "changes", pid, aid });
          return true;
        },
      },
      {
        id: "print",
        label: t("action-print"),
        run: () => {
          window.print();
          return true;
        },
      },
    ];
  }, [t, pid, aid, functions]);
  usePageCommands(commands);
}

const QUALIFIERS = new Set(["restart-only", "timing", "context-merged", "coarse"]);
const CATEGORIES = new Set([
  "logic",
  "parameter",
  "timer-preset",
  "wiring",
  "io-address",
  "interface",
  "call-target",
  "control-flow",
  "order",
  "attribute",
  "hmi-access",
  "added",
  "removed",
  "renamed",
  "moved",
]);
const HISTORY = new Set([
  "created",
  "submit",
  "approve",
  "reject",
  "needs-analysis",
  "invalidated",
]);
const KNOWN_RULES = new Set(["V1", "V2", "V3", "V4", "V5"]);

/** Actor id of accounts added offline by the host operator (`lp-server user-add`). */
const LOCAL_OPERATOR = "lp-server.local-operator";

/** Who set up an account (M8 review F-05): creator, password setter, role granter. */
function AccountHistoryText({ history }: { history: AccountHistory }) {
  const t = useT();
  const who = (p: Person | null) =>
    p === null
      ? t("account-unknown")
      : p.actor_id === LOCAL_OPERATOR
        ? t("account-local-operator")
        : p.display_name;
  const chain = history.controlled_by ?? [];
  return (
    <>
      {t("account-history", {
        created: who(history.created_by),
        password: who(history.password_set_by),
        roles: who(history.roles_granted_by),
      })}
      {"; "}
      {chain.length === 0
        ? t("account-controlled-none")
        : t("account-controlled-by", { list: chain.map(who).join(", ") })}
    </>
  );
}

function sortFunctions(fs: FunctionResult[]): FunctionResult[] {
  const rank = (f: FunctionResult) => (isVerdict(f.verdict) ? VERDICT_ORDER[f.verdict] : 0);
  return [...fs].sort((a, b) => rank(a) - rank(b) || a.id.localeCompare(b.id));
}

function elementLabel(c: DiffChange): string {
  const e = c.element_new ?? c.element_old;
  if (e === undefined) return c.id.slice(0, 12);
  const parts = [e.name ?? e.unit ?? ""];
  if (e.net !== undefined) parts.push(`n${e.net}`);
  if (e.op !== undefined) parts.push(`op${e.op}`);
  if (e.member !== undefined) parts.push(e.member);
  return parts.filter((p) => p !== "").join(" ");
}

/** One change of the diff: element, categories, old → new, source references. */
function ChangeView({ change }: { change: DiffChange }) {
  const t = useT();
  return (
    <div className="lp-change">
      <p>
        <span className="lp-diffmark" aria-hidden="true">
          ~
        </span>{" "}
        <code className="lp-code">{elementLabel(change)}</code>{" "}
        {change.categories.map((c) => (
          <span key={c} className="lp-chip">
            {CATEGORIES.has(c) ? t(`category-${c}`) : c}
          </span>
        ))}
        {change.tags.map((c) => (
          <span key={c} className="lp-chip lp-chip--qualifier">
            {QUALIFIERS.has(c) ? t(`qualifier-${c}`) : c}
          </span>
        ))}
      </p>
      {(change.value_old !== undefined || change.value_new !== undefined) && (
        <dl className="lp-values">
          {change.value_old !== undefined && (
            <>
              <dt>{t("change-old")}</dt>
              <dd>
                <code className="lp-code lp-removed">{change.value_old}</code>
              </dd>
            </>
          )}
          {change.value_new !== undefined && (
            <>
              <dt>{t("change-new")}</dt>
              <dd>
                <code className="lp-code lp-added">{change.value_new}</code>
              </dd>
            </>
          )}
        </dl>
      )}
      {(change.source_old.length > 0 || change.source_new.length > 0) && (
        <p className="lp-note">
          {t("change-source")}{" "}
          <code className="lp-code">
            {[...new Set([...change.source_old, ...change.source_new])].join(", ")}
          </code>
        </p>
      )}
    </div>
  );
}

function IncompletenessView({ inc }: { inc: Record<string, Incompleteness> }) {
  const t = useT();
  return (
    <div className="lp-incomplete">
      <p className="lp-banner__title">{t("sf-incomplete-title")}</p>
      {Object.entries(inc).map(([side, x]) => (
        <div key={side}>
          <p className="lp-note">
            {t("sf-incomplete-version", { version: side })}
            {x.top ? ` ${t("sf-incomplete-top")}` : ""}
          </p>
          <ul>
            {x.contributors.map((c) => (
              <li key={`${c.unit}-${c.network}-${c.op}-${c.reason}-${c.location}`}>
                <code className="lp-code">
                  {c.unit_name} n{c.network}/op{c.op}
                </code>{" "}
                <span lang="en">{c.reason}</span>
                {c.location !== "" && (
                  <>
                    {" "}
                    <code className="lp-code">{c.location}</code>
                  </>
                )}
                {c.elements !== undefined && c.elements.length > 0 && (
                  <details>
                    <summary>{t("sf-incomplete-elements", { n: c.elements.length })}</summary>
                    <ul>
                      {c.elements.map((e) => (
                        <li key={e}>
                          <code className="lp-code">{e}</code>
                        </li>
                      ))}
                    </ul>
                  </details>
                )}
              </li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}

/** One safety function: verdict, qualifiers, rule and reason, evidence path, changes. */
function FunctionCard({
  f,
  changes,
  trace,
}: {
  f: FunctionResult;
  changes: Map<string, DiffChange>;
  trace: string;
}) {
  const t = useT();
  const titleId = `sf-${f.id}`;
  const rule = f.rule.split(" ")[0] ?? f.rule;
  return (
    <article
      className={`lp-sf lp-sf--${f.verdict.replace(" ", "-")}`}
      aria-labelledby={titleId}
      tabIndex={-1}
      data-nav-item="function"
      data-sf={f.id}
    >
      <header className="lp-sf__head">
        <h4 id={titleId}>
          <span className="lp-code">{f.id}</span> {f.name}
        </h4>
        <VerdictBadge verdict={f.verdict} />
        {f.qualifiers.map((q) => (
          <span key={q} className="lp-chip lp-chip--qualifier">
            {QUALIFIERS.has(q) ? t(`qualifier-${q}`) : q}
          </span>
        ))}
      </header>
      <p>
        <span className="lp-chip lp-chip--rule">{t("rule-label", { rule: f.rule })}</span>{" "}
        {KNOWN_RULES.has(rule) ? t(`rule-${rule}`) : ""}
      </p>
      <p className="lp-reason">
        <span className="lp-muted">{t("sf-engine-reason")} </span>
        <span lang="en">{f.reason}</span>
      </p>
      {f.path !== undefined && (
        <EvidencePathView path={f.path} label={t("evidence-path-label", { sf: f.id })} />
      )}
      <p>
        <a href={trace} aria-label={t("trace-link-label", { sf: f.id })}>
          {t("trace-link")}
        </a>
      </p>
      {f.changes.length > 0 && (
        <details>
          <summary>{t("sf-changes", { n: f.changes.length })}</summary>
          {f.changes.map((id) => {
            const c = changes.get(id);
            return c === undefined ? (
              <p key={id}>
                <Hash value={id} />
              </p>
            ) : (
              <ChangeView key={id} change={c} />
            );
          })}
        </details>
      )}
      {(f.inputs_added.length > 0 || f.inputs_removed.length > 0) && (
        <details>
          <summary>
            {t("sf-inputs-changed", {
              added: f.inputs_added.length,
              removed: f.inputs_removed.length,
            })}
          </summary>
          <ul className="lp-list">
            {f.inputs_added.map((x) => (
              <li key={`+${x}`}>
                <span aria-hidden="true">+ </span>
                <span className="lp-visually-hidden">{t("sf-input-added")} </span>
                <code className="lp-code">{x}</code>
              </li>
            ))}
            {f.inputs_removed.map((x) => (
              <li key={`-${x}`}>
                <span aria-hidden="true">− </span>
                <span className="lp-visually-hidden">{t("sf-input-removed")} </span>
                <code className="lp-code">{x}</code>
              </li>
            ))}
          </ul>
        </details>
      )}
      {f.notes.length > 0 && (
        <ul className="lp-list">
          {f.notes.map((n) => (
            <li key={n} lang="en">
              {n}
            </li>
          ))}
        </ul>
      )}
      {f.incompleteness !== undefined && <IncompletenessView inc={f.incompleteness} />}
    </article>
  );
}

/** Moves focus to a section heading without changing the hash (the hash is the route). */
function jumpTo(id: string) {
  const h = document.getElementById(id);
  h?.scrollIntoView?.({ block: "start" });
  h?.focus();
}

/** In-page links to the sections of the analysis page (they never change the route). */
function OnThisPage({ items }: { items: { id: string; label: string }[] }) {
  const t = useT();
  return (
    <nav className="lp-toc lp-noprint" aria-label={t("toc-label")}>
      <ul>
        {items.map((i) => (
          <li key={i.id}>
            <a
              href={`#${i.id}`}
              onClick={(e) => {
                e.preventDefault();
                jumpTo(i.id);
              }}
            >
              {i.label}
            </a>
          </li>
        ))}
      </ul>
    </nav>
  );
}

/** Plain-language meaning of the verdicts and rules, next to the results (ADR-0049). */
function VerdictHelp() {
  const t = useT();
  return (
    <details className="lp-help">
      <summary>{t("verdict-help-summary")}</summary>
      <dl className="lp-glossary lp-glossary--compact">
        <div>
          <dt>
            <VerdictBadge verdict="unknown" />
          </dt>
          <dd>{t("help-verdict-unknown")}</dd>
        </div>
        <div>
          <dt>
            <VerdictBadge verdict="affected" />
          </dt>
          <dd>{t("help-verdict-affected")}</dd>
        </div>
        <div>
          <dt>
            <VerdictBadge verdict="not affected" />
          </dt>
          <dd>{t("help-verdict-not-affected")}</dd>
        </div>
      </dl>
      <p className="lp-note">
        <a href={href({ name: "help" })}>{t("verdict-help-more")}</a>
      </p>
    </details>
  );
}

/** The change-analysis page (J3/J4): verdicts with evidence, findings, re-tests, review. */
export function AnalysisPage({
  pid,
  aid,
  username,
}: {
  pid: string;
  aid: string;
  /** The signed-in user (for the password manager field of the approval form). */
  username?: string | undefined;
}) {
  const t = useT();
  const errorText = useErrorText();
  const [detail, setDetail] = useState<AnalysisDetail | null>(null);
  const functionRefs = useMemo<FunctionRef[]>(
    () =>
      detail === null
        ? []
        : sortFunctions(detail.result.impact.functions).map((f) => ({ id: f.id, name: f.name })),
    [detail],
  );
  useAnalysisCommands(pid, aid, functionRefs);
  const [projectName, setProjectName] = useState<string>(pid);
  const [error, setError] = useState<string | null>(null);

  const fmt = useFormatTime();
  const load = useCallback(() => {
    setError(null);
    api
      .analysis(pid, aid)
      .then(setDetail)
      .catch((e: unknown) =>
        setError(errorText(e instanceof ApiError ? e.code : "server.internal")),
      );
    api
      .project(pid)
      .then((p) => setProjectName(p.name))
      .catch(() => undefined);
  }, [pid, aid, errorText]);

  useEffect(load, [load]);
  useEffect(() => {
    if (detail !== null) {
      document.title = `${detail.summary.id} · ${t("analysis-title-suffix")} · LogicProof`;
    }
  }, [detail, t]);

  const crumbs = [
    { label: t("projects-heading"), href: href({ name: "projects" }) },
    { label: projectName, href: href({ name: "project", pid }) },
    { label: aid },
  ];
  if (error !== null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1}>
        <PageHeader crumbs={crumbs} title={aid} />
        <LoadError message={error} retry={load} />
      </main>
    );
  }
  if (detail === null) {
    return (
      <main className="lp-main lp-main--wide" id="main" tabIndex={-1} aria-busy="true">
        <PageHeader crumbs={crumbs} title={t("loading")} />
        <Skeleton lines={10} />
      </main>
    );
  }
  const { summary, inputs, result, approval } = detail;
  const impact = result.impact;
  const reval = result.revalidation;
  const changes = new Map(impact.diff.changes.map((c) => [c.id, c]));
  const functions = sortFunctions(impact.functions);
  const suggested = reval.tests.filter((x) => x.suggested);
  const notSuggested = reval.tests.filter((x) => !x.suggested);
  const reviewedSteps = ["draft", "in-review", "decision"] as const;
  const stepIndex = summary.status === "draft" ? 0 : summary.status === "in-review" ? 1 : 2;
  const vendorPath = inputs.vendor_compare_path ?? null;
  const differences = blockingCount(result.vendor_compare);
  const showRecon = () => jumpTo("recon-title");
  const verifyCmd = [
    "logicproof verify --pubkey logicproof-server.pub",
    `--old <${inputs.old_path}>`,
    `--new <${inputs.new_path}>`,
    `--register <${inputs.register_path}>`,
    ...(inputs.hints_path !== null ? [`--hints <${inputs.hints_path}>`] : []),
    ...(vendorPath ? [`--vendor-compare <${vendorPath}>`] : []),
    ...(approval?.approval_sha256 ? [`--approval ${summary.id}.approval.json`] : []),
    `${summary.id}.record.json`,
  ].join(" \\\n    ");

  return (
    <main className="lp-main lp-main--wide" id="main" tabIndex={-1}>
      <PageHeader
        crumbs={crumbs}
        title={
          <>
            <span className="lp-code">{summary.id}</span> {summary.title}
          </>
        }
        status={<StatusBadge status={summary.status} />}
        actions={
          <>
            <button
              type="button"
              className="lp-button lp-button--primary"
              onClick={() => jumpTo("review-title")}
            >
              {t("analysis-go-review")}
            </button>
            <a className="lp-button" href={href({ name: "changes", pid, aid: summary.id })}>
              {t("diff-page-open")}
            </a>
            <a className="lp-button" href={downloads.result(pid, summary.id)} download>
              {t("download-result")}
            </a>
            <button type="button" className="lp-button lp-noprint" onClick={() => window.print()}>
              {t("action-print")}
            </button>
          </>
        }
      />
      <ol className="lp-steps" aria-label={t("steps-label")}>
        {reviewedSteps.map((s, i) => (
          <li
            key={s}
            className={i < stepIndex ? "lp-step--done" : i === stepIndex ? "lp-step--current" : ""}
            aria-current={i === stepIndex ? "step" : undefined}
          >
            <span aria-hidden="true">{i < stepIndex ? "✓" : i + 1}</span>{" "}
            {s === "decision" && stepIndex === 2 ? t(`status-${summary.status}`) : t(`step-${s}`)}
          </li>
        ))}
      </ol>

      <div className="lp-summary-strip">
        <VerdictCountsView counts={summary.counts} />
        <VerdictHelp />
      </div>
      <OnThisPage
        items={[
          { id: "sf-title", label: t("sf-heading") },
          { id: "recon-title", label: t("recon-heading") },
          ...(detail.findings !== undefined
            ? [{ id: "findings-title", label: t("findings-heading") }]
            : []),
          { id: "rt-title", label: t("rt-heading") },
          { id: "ch-title", label: t("ch-heading", { n: impact.diff.changes.length }) },
          { id: "review-title", label: t("review-heading") },
          { id: "history-title", label: t("history-heading") },
        ]}
      />
      <dl className="lp-meta">
        <div>
          <dt>{t("meta-author")}</dt>
          <dd>{summary.author.display_name}</dd>
        </div>
        <div>
          <dt>{t("meta-created")}</dt>
          <dd>
            <Time value={summary.created_at} />
          </dd>
        </div>
        <div>
          <dt>{t("meta-old")}</dt>
          <dd>
            <code className="lp-code">{inputs.old_path}</code> ·{" "}
            {t("meta-files", { n: inputs.old_files })} · <Hash value={inputs.old_snapshot} />
          </dd>
        </div>
        <div>
          <dt>{t("meta-new")}</dt>
          <dd>
            <code className="lp-code">{inputs.new_path}</code> ·{" "}
            {t("meta-files", { n: inputs.new_files })} · <Hash value={inputs.new_snapshot} />
          </dd>
        </div>
        <div>
          <dt>{t("meta-register")}</dt>
          <dd>
            <code className="lp-code">{inputs.register_path}</code>
            {inputs.hints_path !== null && (
              <>
                {" · "}
                {t("meta-hints")} <code className="lp-code">{inputs.hints_path}</code>
              </>
            )}
          </dd>
        </div>
        {vendorPath !== null && (
          <div>
            <dt>{t("meta-vendor-compare")}</dt>
            <dd>
              <code className="lp-code">{vendorPath}</code> ·{" "}
              {t("meta-typed-by", {
                name:
                  inputs.vendor_compare_typist?.display_name ??
                  inputs.vendor_compare_typed_by ??
                  "",
              })}
            </dd>
          </div>
        )}
        <div>
          <dt>{t("meta-mode")}</dt>
          <dd>
            <code className="lp-code">{impact.mode}</code> ·{" "}
            <code className="lp-code">{impact.analysis_version}</code>
          </dd>
        </div>
        <div>
          <dt>{t("meta-impact-hash")}</dt>
          <dd>
            <Hash value={result.impact_hash} />
          </dd>
        </div>
        <div>
          <dt>{t("meta-record-hash")}</dt>
          <dd>
            <Hash value={detail.record_hash} />
          </dd>
        </div>
        {detail.sandbox && (
          <div>
            <dt>{t("sbx-label")}</dt>
            <dd>
              <SandboxView sandbox={detail.sandbox} />
            </dd>
          </div>
        )}
      </dl>

      {vendorPath !== null && differences > 0 && (
        <Banner kind="warning" title={t("recon-banner", { n: differences })}>
          <p>{t("recon-banner-body")}</p>
          <p>
            <button type="button" className="lp-button" onClick={showRecon}>
              {t("recon-banner-show")}
            </button>
          </p>
        </Banner>
      )}
      {(inputs.old_blocking || inputs.new_blocking) && (
        <Banner kind="warning" title={t("banner-blocking")}>
          <p>{t("banner-blocking-body")}</p>
        </Banner>
      )}
      {impact.incomplete.unresolved_calls > 0 && (
        <Banner
          kind="warning"
          title={t("banner-incomplete", { n: impact.incomplete.unresolved_calls })}
        >
          <ul className="lp-list">
            {impact.incomplete.calls.map((c) => (
              <li key={c.call}>
                <code className="lp-code">{c.call}</code>{" "}
                <span className="lp-muted">
                  ({c.versions.map((v) => t("version-name", { version: v })).join(", ")})
                </span>
              </li>
            ))}
          </ul>
        </Banner>
      )}

      <div className="lp-layout">
        <div className="lp-layout__main">
          <section aria-labelledby="sf-title" className="lp-section">
            <h3 id="sf-title" tabIndex={-1}>
              {t("sf-heading")}
            </h3>
            <p className="lp-note">
              {t("sf-summary", {
                affected: summary.counts.affected,
                unknown: summary.counts.unknown,
                notAffected: summary.counts.not_affected,
                changes: impact.diff.summary.changes,
              })}
            </p>
            {functions.length === 0 && <p className="lp-prose">{t("sf-none")}</p>}
            {functions.map((f) => (
              <FunctionCard
                key={f.id}
                f={f}
                changes={changes}
                trace={href({ name: "trace", pid, aid, sf: f.id })}
              />
            ))}
            {impact.not_analysed.length > 0 && (
              <p className="lp-note">
                {t("sf-not-analysed")}{" "}
                {impact.not_analysed.map((x) => (
                  <code key={x} className="lp-code lp-inline-item">
                    {x}
                  </code>
                ))}
              </p>
            )}
          </section>

          <ReconciliationView
            recon={result.vendor_compare}
            reconHash={result.vendor_compare_hash}
            impact={impact}
            inputs={inputs}
            headingId="recon-title"
          />

          <FindingsSection
            detail={detail}
            pid={pid}
            onChange={setDetail}
            headingId="findings-title"
          />

          <section aria-labelledby="ua-title" className="lp-section">
            <h3 id="ua-title" tabIndex={-1}>
              {t("ua-heading")}
            </h3>
            <p className="lp-note">{t("ua-intro")}</p>
            {impact.unchanged_affected.length === 0 ? (
              <p className="lp-prose">{t("none-found")}</p>
            ) : (
              <ul className="lp-list lp-list--cards">
                {impact.unchanged_affected.map((u) => (
                  <li key={u.unit}>
                    <p>
                      <span aria-hidden="true">▲ </span>
                      <code className="lp-code">{u.name}</code>
                      {u.f_unit && <span className="lp-chip lp-chip--f">{t("f-unit")}</span>}{" "}
                      {t("ua-functions", { list: u.functions.join(", ") })}
                    </p>
                    {u.path !== undefined && (
                      <EvidencePathView
                        path={u.path}
                        label={t("evidence-path-unit-label", { unit: u.name })}
                      />
                    )}
                  </li>
                ))}
              </ul>
            )}
          </section>

          <section aria-labelledby="nc-title" className="lp-section">
            <h3 id="nc-title" tabIndex={-1}>
              {t("nc-heading")}
            </h3>
            <p className="lp-note">{t("nc-intro")}</p>
            {impact.not_called.length === 0 ? (
              <p className="lp-prose">{t("none-found")}</p>
            ) : (
              <ul className="lp-list">
                {impact.not_called.map((n) => (
                  <li key={n.change}>
                    <code className="lp-code">{n.element}</code>{" "}
                    {Object.entries(n.not_called_in).map(([side, units]) => (
                      <span key={side} className="lp-muted">
                        {t("nc-in", { version: side, units: units.join(", ") })}{" "}
                      </span>
                    ))}
                  </li>
                ))}
              </ul>
            )}
          </section>

          {(impact.reached_no_output.length > 0 || impact.unmapped_seeds.length > 0) && (
            <section aria-labelledby="rno-title" className="lp-section">
              <h3 id="rno-title">{t("rno-heading")}</h3>
              <p className="lp-note">{t("rno-intro")}</p>
              <ul className="lp-list">
                {[...impact.reached_no_output, ...impact.unmapped_seeds].map((x) => (
                  <li key={x}>
                    <code className="lp-code">{x}</code>
                  </li>
                ))}
              </ul>
            </section>
          )}

          <section aria-labelledby="rt-title" className="lp-section">
            <h3 id="rt-title" tabIndex={-1}>
              {t("rt-heading")}
            </h3>
            <p className="lp-note">{t("rt-intro")}</p>
            <TableWrap label={t("rt-suggested", { n: suggested.length })}>
              <table className="lp-table">
                <caption>{t("rt-suggested", { n: suggested.length })}</caption>
                <thead>
                  <tr>
                    <th scope="col">{t("col-test")}</th>
                    <th scope="col">{t("col-functions")}</th>
                    <th scope="col">{t("col-why")}</th>
                  </tr>
                </thead>
                <tbody>
                  {suggested.length === 0 && (
                    <tr>
                      <td colSpan={3}>{t("rt-none-suggested")}</td>
                    </tr>
                  )}
                  {suggested.map((x) => (
                    <tr key={x.id}>
                      <th scope="row">
                        <span aria-hidden="true">▶ </span>
                        <span className="lp-code">{x.id}</span>
                        {x.title !== undefined && <span className="lp-test-title"> {x.title}</span>}
                      </th>
                      <td>{x.functions.join(", ")}</td>
                      <td>
                        {x.reasons.map((r) => (
                          <p key={`${r.rule}-${r.text}`}>
                            <span className="lp-chip lp-chip--rule">{r.rule}</span>{" "}
                            <span lang="en">{r.text}</span>
                          </p>
                        ))}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </TableWrap>
            {notSuggested.length > 0 && (
              <TableWrap label={t("rt-not-suggested", { n: notSuggested.length })}>
                <table className="lp-table">
                  <caption>{t("rt-not-suggested", { n: notSuggested.length })}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{t("col-test")}</th>
                      <th scope="col">{t("col-functions")}</th>
                      <th scope="col">{t("col-why-not")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {notSuggested.map((x) => (
                      <tr key={x.id}>
                        <th scope="row">
                          <span className="lp-code">{x.id}</span>
                          {x.title !== undefined && (
                            <span className="lp-test-title"> {x.title}</span>
                          )}
                        </th>
                        <td>{x.functions.join(", ")}</td>
                        <td>
                          {x.reasons.map((r) => (
                            <p key={`${r.rule}-${r.text}`}>
                              <span className="lp-chip lp-chip--rule">{r.rule}</span>{" "}
                              <span lang="en">{r.text}</span>
                            </p>
                          ))}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </TableWrap>
            )}
            {reval.items.length > 0 && (
              <>
                <h4>{t("rt-items")}</h4>
                <ul className="lp-list">
                  {reval.items.map((x) => (
                    <li key={`${x.rule}-${x.subject}`}>
                      <span className="lp-chip lp-chip--rule">{x.rule}</span>{" "}
                      <code className="lp-code">{x.subject}</code> <span lang="en">{x.text}</span>
                    </li>
                  ))}
                </ul>
              </>
            )}
            {reval.flags.length > 0 && (
              <>
                <h4>{t("rt-flags")}</h4>
                <ul className="lp-list">
                  {reval.flags.map((x) => (
                    <li key={`${x.rule}-${x.function}`}>
                      <span aria-hidden="true">! </span>
                      <span className="lp-code">{x.function}</span> <span lang="en">{x.text}</span>
                    </li>
                  ))}
                </ul>
              </>
            )}
          </section>

          <section aria-labelledby="ch-title" className="lp-section">
            <h3 id="ch-title" tabIndex={-1}>
              {t("ch-heading", { n: impact.diff.changes.length })}
            </h3>
            {impact.diff.changes.length === 0 ? (
              <p className="lp-prose">{t("ch-none")}</p>
            ) : (
              impact.diff.changes.map((c) => <ChangeView key={c.id} change={c} />)
            )}
          </section>
        </div>

        <aside className="lp-layout__side" aria-label={t("review-aside-label")}>
          <ReviewPanel detail={detail} pid={pid} onChange={setDetail} username={username} />
          {approval !== null && (
            <section className="lp-card lp-approval" aria-labelledby="approval-title">
              <h3 id="approval-title">{t("approval-heading")}</h3>
              <dl className="lp-meta lp-meta--stack">
                <div>
                  <dt>{t("approval-by")}</dt>
                  <dd>
                    {approval.approver.display_name} ({t(`role-${approval.role}`)})
                  </dd>
                </div>
                <div>
                  <dt>{t("approval-at")}</dt>
                  <dd>
                    <Time value={approval.at} />
                  </dd>
                </div>
                <div>
                  <dt>{t("approval-reason")}</dt>
                  <dd>{approval.reason}</dd>
                </div>
                {approval.author_account && (
                  <div>
                    <dt>{t("approval-author-account")}</dt>
                    <dd>
                      <AccountHistoryText history={approval.author_account} />
                    </dd>
                  </div>
                )}
                {approval.approver_account && (
                  <div>
                    <dt>{t("approval-approver-account")}</dt>
                    <dd>
                      <AccountHistoryText history={approval.approver_account} />
                    </dd>
                  </div>
                )}
                <div>
                  <dt>{t("approval-policy")}</dt>
                  <dd>
                    <code className="lp-code">{approval.policy}</code>
                  </dd>
                </div>
                <div>
                  <dt>{t("meta-record-hash")}</dt>
                  <dd>
                    <Hash value={approval.record_hash} />
                  </dd>
                </div>
                <div>
                  <dt>{t("approval-file-hash")}</dt>
                  <dd>
                    <Hash value={approval.record_sha256} />
                  </dd>
                </div>
                <div>
                  <dt>{t("approval-key")}</dt>
                  <dd>
                    <Hash value={approval.key_id} />
                  </dd>
                </div>
                {approval.statement_version && (
                  <div>
                    <dt>{t("approval-statement")}</dt>
                    <dd>
                      <code className="lp-code">
                        {t("approval-statement-version", { v: approval.statement_version })}
                      </code>
                    </dd>
                  </div>
                )}
                {approval.dispositions_sha256 && (
                  <div>
                    <dt>{t("approval-dispositions")}</dt>
                    <dd>
                      <Hash value={approval.dispositions_sha256} />
                    </dd>
                  </div>
                )}
                {approval.sandbox && (
                  <div>
                    <dt>{t("sbx-approval-label")}</dt>
                    <dd>
                      <SandboxView sandbox={approval.sandbox} />
                    </dd>
                  </div>
                )}
              </dl>
              <p className="lp-button-row">
                <a
                  className="lp-button lp-button--primary"
                  href={downloads.record(pid, summary.id)}
                  download
                >
                  {t("approval-download-record")}
                </a>
                {approval.approval_sha256 && (
                  <a
                    className="lp-button lp-button--primary"
                    href={downloads.approval(pid, summary.id)}
                    download
                  >
                    {t("approval-download-approval")}
                  </a>
                )}
                <a className="lp-button" href={downloads.publicKey()} download>
                  {t("approval-download-key")}
                </a>
              </p>
              {approval.approval_sha256 && <p className="lp-note">{t("approval-file-note")}</p>}
              <h4>{t("verify-heading")}</h4>
              <p className="lp-note">{t("verify-intro")}</p>
              <pre className="lp-code lp-pre">{verifyCmd}</pre>
            </section>
          )}
          {(detail.superseded_approvals ?? []).length > 0 && (
            <section className="lp-card" aria-labelledby="superseded-title">
              <h3 id="superseded-title">{t("superseded-heading")}</h3>
              <ol className="lp-history">
                {(detail.superseded_approvals ?? []).map((a) => (
                  <li key={`${a.at}-${a.approval_sha256 ?? a.record_sha256}`}>
                    <p>{t("superseded-item", { name: a.approver.display_name, at: fmt(a.at) })}</p>
                    {a.invalidated && (
                      <p className="lp-note">
                        {t(
                          a.invalidated.change === "rule-set"
                            ? "superseded-why-rule-set"
                            : "superseded-why",
                          {
                            when: fmt(a.invalidated.at),
                            by: a.invalidated.by.display_name,
                            seq: a.invalidated.audit_seq,
                          },
                        )}
                      </p>
                    )}
                    {a.approval_sha256 && (
                      <p className="lp-note">
                        {t("approval-statement")} <Hash value={a.approval_sha256} />
                      </p>
                    )}
                  </li>
                ))}
              </ol>
            </section>
          )}
          <section className="lp-card" aria-labelledby="history-title">
            <h3 id="history-title" tabIndex={-1}>
              {t("history-heading")}
            </h3>
            <ol className="lp-history">
              {detail.history.map((h) => (
                <li key={h.audit_seq}>
                  <p>
                    <strong>{HISTORY.has(h.action) ? t(`history-${h.action}`) : h.action}</strong> ·{" "}
                    {h.actor.display_name}
                    {h.role !== null && ` (${t(`role-${h.role}`)})`}
                  </p>
                  <p className="lp-note">
                    <Time value={h.at} /> · {t("history-audit", { seq: h.audit_seq })}
                  </p>
                  {h.reason !== null && <p className="lp-quote">{h.reason}</p>}
                </li>
              ))}
            </ol>
          </section>
        </aside>
      </div>
    </main>
  );
}
