import { type FormEvent, useId, useRef, useState } from "react";
import { ApiError, api } from "../api/client";
import type { AnalysisDetail, DispositionKind, FindingInfo } from "../api/types";
import { type Draft, textStats, useDraft } from "../drafts";
import { useErrorText, useT } from "../i18n/useT";
import { VerdictBadge } from "./Badges";
import { Banner } from "./Banner";
import { useConfirm } from "./ConfirmDialog";
import { ReconBadge, type ReconStatus } from "./Reconciliation";
import { RuleChecksStatus, RuleFindingDetails } from "./RuleChecks";
import { Time } from "./Time";
import { useToast } from "./Toasts";

const RECON: Record<string, ReconStatus> = {
  R1: "only-vendor",
  R2: "only-logicproof",
  R3: "no-match",
  R4: "signature",
};

/** DOM id of a finding's card (links from the review panel and the error summary). */
export function findingAnchor(id: string): string {
  return `finding-${id}`;
}

/** Moves focus to a finding's card without changing the hash (the hash is the route). */
export function focusFinding(id: string): void {
  const el = document.getElementById(findingAnchor(id));
  // jsdom has no scrollIntoView.
  el?.scrollIntoView?.({ block: "start" });
  el?.focus();
}

/**
 * Fluent id of a disposition label or help text. On a rule finding, `confirmed` reads
 * "Accepted deviation" and the help texts speak of the rule (ADR-0038).
 */
export function dispositionMessageId(
  what: "kind" | "help",
  source: FindingInfo["source"],
  kind: DispositionKind,
): string {
  if (source === "rule" && (what === "help" || kind === "confirmed")) {
    return `disp-${what}-rule-${kind}`;
  }
  return `disp-${what}-${kind}`;
}

/** "N of M findings dispositioned" and what is still open (ADR-0034). */
export function FindingsProgress({
  detail,
  showLink = false,
}: {
  detail: AnalysisDetail;
  /** Offer a link to the findings section when some are still open. */
  showLink?: boolean;
}) {
  const t = useT();
  const st = detail.findings_status;
  if (detail.findings === undefined) return null;
  if (st === null || st === undefined) {
    return <p className="lp-prose">{t("findings-unreadable")}</p>;
  }
  const open = st.open_blocking.length;
  return (
    <div className="lp-findings-progress" data-testid="findings-progress">
      <p>
        <strong>{t("findings-progress", { done: st.dispositioned, total: st.total })}</strong>
      </p>
      {st.total > 0 && (
        <p className={open > 0 ? "lp-prose" : "lp-success"}>
          {open > 0 ? (
            <>
              <span aria-hidden="true">! </span>
              {t("findings-open", { n: open })}{" "}
              {showLink && (
                <a
                  href={`#${findingAnchor(st.open_blocking[0] ?? "")}`}
                  onClick={(e) => {
                    e.preventDefault();
                    focusFinding(st.open_blocking[0] ?? "");
                  }}
                >
                  {t("findings-show")}
                </a>
              )}
            </>
          ) : (
            <>
              <span aria-hidden="true">✓ </span>
              {t("findings-all-done")}
            </>
          )}
        </p>
      )}
    </div>
  );
}

function errorCodes(err: unknown): string[] {
  if (!(err instanceof ApiError)) return ["server.internal"];
  return err.violations.length > 0 ? [...err.violations] : [err.code];
}

type DispField = "kind" | "justification";

function dispField(code: string): DispField | null {
  if (code.startsWith("justification.")) return "justification";
  if (code === "disposition.kind") return "kind";
  return null;
}

/**
 * Says that a field holds text restored from this device and offers to discard it (with
 * undo). Nothing is shown when the field holds no restored draft.
 */
export function DraftNote({ draft, initial = "" }: { draft: Draft; initial?: string }) {
  const t = useT();
  const toast = useToast();
  if (!draft.restored) return null;
  return (
    <p className="lp-note lp-draft-note">
      <span aria-hidden="true">↺ </span>
      {t("draft-restored")}{" "}
      <button
        type="button"
        className="lp-linkbutton"
        onClick={() => {
          const before = draft.value;
          draft.set(initial);
          draft.clear();
          toast({
            kind: "info",
            text: t("draft-discarded"),
            action: { label: t("undo"), run: () => draft.set(before) },
          });
        }}
      >
        {t("draft-discard")}
      </button>
    </p>
  );
}

/**
 * A live count of what the text field holds against the server's rule: characters, and with
 * `words` > 0 also words (lp-workflow `is_sentence`). Met or not is a mark plus words.
 */
export function SentenceCount({
  id,
  text,
  min,
  words = 3,
}: {
  id: string;
  text: string;
  min: number;
  words?: number;
}) {
  const t = useT();
  const st = textStats(text);
  const ok = st.chars >= min && st.words >= words;
  const key = words > 0 ? "counter-sentence" : "counter-chars";
  return (
    <p id={id} className={`lp-note lp-counter${ok ? " lp-counter--ok" : ""}`}>
      <span aria-hidden="true">{ok ? "✓ " : "○ "}</span>
      {t(ok ? `${key}-ok` : key, { chars: st.chars, words: st.words, min, minWords: words })}
    </p>
  );
}

/** The disposition form of one finding: kind (radio group) and justification. */
function DispositionForm({
  f,
  detail,
  pid,
  onChange,
}: {
  f: FindingInfo;
  detail: AnalysisDetail;
  pid: string;
  onChange: (d: AnalysisDetail) => void;
}) {
  const t = useT();
  const errorText = useErrorText();
  const id = useId();
  const confirm = useConfirm();
  const [kind, setKind] = useState<DispositionKind | null>(f.disposition?.kind ?? null);
  const draft = useDraft(
    [pid, detail.summary.id, f.id, "justification"],
    f.disposition?.justification ?? "",
  );
  const justification = draft.value;
  const setJustification = (next: string | ((prev: string) => string)) =>
    draft.set(typeof next === "function" ? next(draft.value) : next);
  const [errors, setErrors] = useState<{ code: string; field: DispField | null }[]>([]);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);
  const textRef = useRef<HTMLTextAreaElement>(null);
  const required = kind !== null && f.justification_required.includes(kind);
  const errorsOf = (field: DispField | null) => errors.filter((e) => e.field === field);
  const errId = (field: DispField | "form") => `${id}-err-${field}`;

  function show(codes: string[]) {
    const items = codes.map((code) => ({ code, field: dispField(code) }));
    setErrors(items);
    // Focus the first field in error, else the form's error text (3.3.1).
    requestAnimationFrame(() => {
      const first = items[0];
      if (first?.field === "justification") textRef.current?.focus();
      else if (first?.field === "kind") document.getElementById(`${id}-kind-0`)?.focus();
      else document.getElementById(errId("form"))?.focus();
    });
  }

  async function submit(e: FormEvent) {
    e.preventDefault();
    setDone(false);
    if (kind === null) {
      show(["disposition.choose"]);
      return;
    }
    if (required && justification.trim() === "") {
      show(["justification.missing"]);
      return;
    }
    // FR-054: a change after approval withdraws the approval; say so before sending.
    if (detail.summary.status === "approved") {
      const ok = await confirm({
        title: t("confirm-disp-title", { subject: f.subject }),
        body: [t("confirm-disp-body", { id: detail.summary.id })],
        confirmLabel: t("confirm-disp-ok"),
        danger: true,
      });
      if (!ok) return;
    }
    setBusy(true);
    try {
      const trimmed = justification.trim();
      const d = await api.dispose(pid, detail.summary.id, f.id, {
        kind,
        ...(trimmed === "" ? {} : { justification: trimmed }),
      });
      setErrors([]);
      setDone(true);
      draft.clear();
      onChange(d);
    } catch (err) {
      show(errorCodes(err));
    } finally {
      setBusy(false);
    }
  }

  function textOf(code: string): string {
    return code === "disposition.choose" ? t("disp-choose") : errorText(code);
  }

  const kindErrors = errorsOf("kind");
  const justErrors = errorsOf("justification");
  const formErrors = errorsOf(null);
  // A missing choice is reported on the radio group.
  const kindMsgs = [...kindErrors, ...formErrors.filter((x) => x.code === "disposition.choose")];
  const otherMsgs = formErrors.filter((x) => x.code !== "disposition.choose");
  const used = (n: number) => {
    const c = f.candidates[n];
    if (c === undefined) return;
    setJustification((prev) => (prev.trim() === "" ? c : `${prev.trimEnd()} ${c}`));
    textRef.current?.focus();
  };

  return (
    <form className="lp-form lp-finding__form" onSubmit={submit} noValidate>
      {f.candidates.length > 0 && (
        <details className="lp-finding__candidates">
          <summary>{t("finding-candidates", { n: f.candidates.length })}</summary>
          <ul className="lp-list">
            {f.candidates.map((c, n) => (
              <li key={c}>
                <span lang="en">{c}</span>{" "}
                <button
                  type="button"
                  className="lp-button lp-button--small"
                  aria-label={t("finding-candidate-use-label", { n: n + 1, subject: f.subject })}
                  onClick={() => used(n)}
                >
                  {t("finding-candidate-use")}
                </button>
              </li>
            ))}
          </ul>
        </details>
      )}
      {/* The group's error is identified in text and referenced by the group (3.3.1). */}
      <fieldset
        className="lp-fieldset lp-radios"
        aria-describedby={kindMsgs.length > 0 ? errId("kind") : undefined}
      >
        <legend>{t("disp-legend", { subject: f.subject })}</legend>
        {kindMsgs.length > 0 && (
          <p id={errId("kind")} className="lp-field-error">
            {kindMsgs.map((x) => textOf(x.code)).join(" ")}
          </p>
        )}
        {f.allowed.map((k, n) => (
          <div key={k} className="lp-check">
            <input
              id={`${id}-kind-${n}`}
              type="radio"
              name={`${id}-kind`}
              value={k}
              checked={kind === k}
              onChange={() => setKind(k)}
              aria-describedby={`${id}-kind-${n}-help`}
            />
            <label htmlFor={`${id}-kind-${n}`}>
              {t(dispositionMessageId("kind", f.source, k))}
              <span id={`${id}-kind-${n}-help`} className="lp-note lp-block">
                {t(dispositionMessageId("help", f.source, k))}
              </span>
            </label>
          </div>
        ))}
      </fieldset>
      <div className="lp-field">
        <label htmlFor={`${id}-justification`}>
          {t("disp-justification")} {required ? t("disp-required") : t("disp-optional")}
        </label>
        {justErrors.length > 0 && (
          <p id={errId("justification")} className="lp-field-error">
            {justErrors.map((x) => textOf(x.code)).join(" ")}
          </p>
        )}
        <textarea
          id={`${id}-justification`}
          ref={textRef}
          className="lp-input lp-textarea"
          value={justification}
          onChange={(e) => setJustification(e.target.value)}
          aria-describedby={[
            justErrors.length > 0 ? errId("justification") : "",
            `${id}-justification-help`,
            `${id}-justification-count`,
          ]
            .filter((x) => x !== "")
            .join(" ")}
          aria-invalid={justErrors.length > 0 || undefined}
          aria-required={required || undefined}
          rows={3}
        />
        <p id={`${id}-justification-help`} className="lp-note">
          {t("disp-justification-help", { min: detail.policy.min_reason_chars })}
        </p>
        <SentenceCount
          id={`${id}-justification-count`}
          text={justification}
          min={detail.policy.min_reason_chars}
        />
        <DraftNote draft={draft} initial={f.disposition?.justification ?? ""} />
      </div>
      {otherMsgs.length > 0 && (
        <p id={errId("form")} className="lp-field-error" tabIndex={-1} role="alert">
          {otherMsgs.map((x) => textOf(x.code)).join(" ")}
        </p>
      )}
      <p className="lp-button-row">
        <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
          {t("disp-save")}
        </button>
      </p>
      <div role="status">
        {done && (
          <p className="lp-success">
            <span aria-hidden="true">✓ </span>
            {t("disp-saved", { subject: f.subject })}
          </p>
        )}
      </div>
    </form>
  );
}

/** The comment thread of one finding (FR-056): plain text, rendered as text. */
function Comments({
  f,
  detail,
  pid,
  onChange,
}: {
  f: FindingInfo;
  detail: AnalysisDetail;
  pid: string;
  onChange: (d: AnalysisDetail) => void;
}) {
  const t = useT();
  const errorText = useErrorText();
  const id = useId();
  const draft = useDraft([pid, detail.summary.id, f.id, "comment"]);
  const text = draft.value;
  const setText = draft.set;
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);
  const ref = useRef<HTMLTextAreaElement>(null);
  const allowed = detail.actions.comment?.allowed ?? false;

  async function submit(e: FormEvent) {
    e.preventDefault();
    setDone(false);
    if (text.trim() === "") {
      setError(errorText("comment.empty"));
      ref.current?.focus();
      return;
    }
    setBusy(true);
    try {
      const d = await api.comment(pid, detail.summary.id, f.id, text);
      setText("");
      draft.clear();
      setError(null);
      setDone(true);
      onChange(d);
    } catch (err) {
      setError(errorCodes(err).map(errorText).join(" "));
      ref.current?.focus();
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="lp-comments">
      <h5>{t("cmt-heading", { n: f.comments.length })}</h5>
      {f.comments.length === 0 ? (
        <p className="lp-note">{t("cmt-none")}</p>
      ) : (
        <ol className="lp-comments__list">
          {f.comments.map((c) => (
            <li key={c.audit_seq} className="lp-comments__item">
              <p className="lp-note">
                <strong>{c.by.display_name}</strong> · <Time value={c.at} /> ·{" "}
                {t("history-audit", { seq: c.audit_seq })}
              </p>
              {/* Plain text: React escapes it; line breaks are kept by CSS. */}
              <p className="lp-comment">{c.text}</p>
              {c.mentions.length > 0 && (
                <p className="lp-note">
                  {t("cmt-mentions", { list: c.mentions.map((m) => m.display_name).join(", ") })}
                </p>
              )}
            </li>
          ))}
        </ol>
      )}
      {allowed && (
        <form className="lp-form" onSubmit={submit} noValidate>
          <div className="lp-field">
            <label htmlFor={`${id}-comment`}>{t("cmt-label", { subject: f.subject })}</label>
            {error !== null && (
              <p id={`${id}-comment-error`} className="lp-field-error">
                {error}
              </p>
            )}
            <textarea
              id={`${id}-comment`}
              data-shortcut="comment"
              ref={ref}
              className="lp-input lp-textarea"
              value={text}
              onChange={(e) => setText(e.target.value)}
              aria-describedby={`${error !== null ? `${id}-comment-error ` : ""}${id}-comment-help`}
              aria-invalid={error !== null || undefined}
              rows={2}
            />
            <p id={`${id}-comment-help`} className="lp-note">
              {t("cmt-help")}
            </p>
            <DraftNote draft={draft} />
          </div>
          <p className="lp-button-row">
            <button type="submit" className="lp-button" aria-busy={busy}>
              {t("cmt-add")}
            </button>
          </p>
          <div role="status">
            {done && (
              <p className="lp-success">
                <span aria-hidden="true">✓ </span>
                {t("cmt-added")}
              </p>
            )}
          </div>
        </form>
      )}
    </div>
  );
}

/** One finding: what LogicProof flags, the disposition in force, the form and the comments. */
function FindingCard({
  f,
  detail,
  pid,
  onChange,
}: {
  f: FindingInfo;
  detail: AnalysisDetail;
  pid: string;
  onChange: (d: AnalysisDetail) => void;
}) {
  const t = useT();
  const titleId = `${findingAnchor(f.id)}-title`;
  const d = f.disposition;
  const allowed = detail.actions.disposition?.allowed ?? false;
  const recon = RECON[f.kind];
  const open = f.blocking && d === null;
  return (
    <article
      id={findingAnchor(f.id)}
      className={`lp-finding${open ? " lp-finding--open" : ""}`}
      aria-labelledby={titleId}
      tabIndex={-1}
      data-nav-item="finding"
    >
      <header className="lp-sf__head">
        <h4 id={titleId}>
          <span className="lp-muted">{t(`finding-source-${f.source}`)}:</span>{" "}
          <code className="lp-code">{f.subject}</code>
        </h4>
        {f.source === "reconciliation" && recon !== undefined && <ReconBadge status={recon} />}
        {f.source === "verdict" && <VerdictBadge verdict={f.kind} />}
        {f.source === "rule" && <span className="lp-chip lp-chip--rule">{f.kind}</span>}
        {f.blocking && <span className="lp-chip">{t("finding-blocking")}</span>}
      </header>
      {f.source === "rule" ? (
        <RuleFindingDetails f={f} detail={detail} />
      ) : (
        <p className="lp-reason">
          <span className="lp-muted">{t("finding-says")} </span>
          <span lang="en">{f.text}</span>
        </p>
      )}
      <div className="lp-finding__disposition">
        <p>
          <strong>{t("disp-current")}:</strong>{" "}
          {d === null ? (
            <span>
              <span aria-hidden="true">○ </span>
              {t("disp-none")}
            </span>
          ) : (
            <span>
              <span aria-hidden="true">✓ </span>
              {d.role !== null
                ? t("disp-recorded-role", {
                    kind: t(dispositionMessageId("kind", f.source, d.kind)),
                    name: d.by.display_name,
                    role: t(`role-${d.role}`),
                  })
                : t("disp-recorded", {
                    kind: t(dispositionMessageId("kind", f.source, d.kind)),
                    name: d.by.display_name,
                  })}
              {" · "}
              <Time value={d.at} /> · {t("history-audit", { seq: d.audit_seq })}
            </span>
          )}
        </p>
        {d !== null && d.justification !== "" && <p className="lp-quote">{d.justification}</p>}
      </div>
      {allowed ? (
        <DispositionForm f={f} detail={detail} pid={pid} onChange={onChange} />
      ) : (
        f.candidates.length > 0 && (
          <details className="lp-finding__candidates">
            <summary>{t("finding-candidates", { n: f.candidates.length })}</summary>
            <ul className="lp-list">
              {f.candidates.map((c) => (
                <li key={c} lang="en">
                  {c}
                </li>
              ))}
            </ul>
          </details>
        )
      )}
      <Comments f={f} detail={detail} pid={pid} onChange={onChange} />
      <p className="lp-note">
        {t("finding-id")} <code className="lp-code lp-hash lp-finding__id">{f.id}</code>
      </p>
    </article>
  );
}

/**
 * How the dispositions map to the terms of the PRD review journey J3 (ADR-0034 addendum,
 * Q-34-1): "Agree", "Not relevant (reason)", "Needs analysis".
 */
function J3Help() {
  const t = useT();
  return (
    <details>
      <summary>{t("findings-j3-summary")}</summary>
      <ul className="lp-list">
        <li>{t("findings-j3-agree")}</li>
        <li>{t("findings-j3-not-relevant")}</li>
        <li>{t("findings-j3-needs-analysis")}</li>
        <li>{t("findings-j3-product-defect")}</li>
      </ul>
    </details>
  );
}

/**
 * Findings that need a disposition (ADR-0034, FR-040, FR-052): blocking reconciliation
 * differences, safety-function verdicts and rule findings (ADR-0038), with the check status
 * of every rule. The server enforces every rule; the page shows what the server allows and
 * its error codes.
 */
export function FindingsSection({
  detail,
  pid,
  onChange,
  headingId,
}: {
  detail: AnalysisDetail;
  pid: string;
  onChange: (d: AnalysisDetail) => void;
  headingId: string;
}) {
  const t = useT();
  const errorText = useErrorText();
  const [onlyOpen, setOnlyOpen] = useState(false);
  const findings = detail.findings;
  if (findings === undefined) return null;
  const may = detail.actions.disposition;
  const status = detail.summary.status;
  const openOnes = findings.filter((f) => f.blocking && f.disposition === null);
  const shown = onlyOpen ? openOnes : findings;
  return (
    <section aria-labelledby={headingId} className="lp-section lp-findings">
      <h3 id={headingId} tabIndex={-1}>
        {t("findings-heading")}
      </h3>
      <p className="lp-prose">{t("findings-intro")}</p>
      <J3Help />
      <FindingsProgress detail={detail} />
      <RuleChecksStatus detail={detail} />
      {status === "approved" && may?.allowed && (
        <Banner kind="warning" title={t("disp-approved-warning")} />
      )}
      {may !== undefined && !may.allowed && may.reason !== null && findings.length > 0 && (
        <p className="lp-note">
          {t("disp-cannot")} {errorText(may.reason)}
        </p>
      )}
      {findings.length === 0 && detail.findings_status && (
        <p className="lp-prose">{t("findings-none")}</p>
      )}
      {findings.length > 1 && (
        <fieldset className="lp-segmented lp-findings__filter">
          <legend>{t("findings-show-legend")}</legend>
          <button
            type="button"
            className="lp-button lp-button--seg"
            aria-pressed={!onlyOpen}
            onClick={() => setOnlyOpen(false)}
          >
            {t("findings-show-all", { n: findings.length })}
          </button>
          <button
            type="button"
            className="lp-button lp-button--seg"
            aria-pressed={onlyOpen}
            onClick={() => setOnlyOpen(true)}
          >
            {t("findings-show-open", { n: openOnes.length })}
          </button>
        </fieldset>
      )}
      {onlyOpen && openOnes.length === 0 && <p className="lp-prose">{t("findings-open-none")}</p>}
      {shown.map((f) => (
        <FindingCard key={f.id} f={f} detail={detail} pid={pid} onChange={onChange} />
      ))}
    </section>
  );
}
