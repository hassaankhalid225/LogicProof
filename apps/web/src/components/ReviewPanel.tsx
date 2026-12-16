import { type FormEvent, type MouseEvent, useEffect, useId, useRef, useState } from "react";
import { ApiError, api } from "../api/client";
import type { Action, AnalysisDetail } from "../api/types";
import { useErrorText, useT } from "../i18n/useT";
import { Banner } from "./Banner";

type Field = "reason" | "statement" | "password" | "back";

/** The field an error code is about, for the link in the error summary. */
function fieldOf(code: string, sendBack: boolean): Field | null {
  if (code.startsWith("reason.")) return sendBack ? "back" : "reason";
  if (code === "statement.unconfirmed") return "statement";
  if (code.startsWith("reauth.")) return "password";
  return null;
}

type ErrorItem = { code: string; text: string; field: Field | null };

/**
 * Review actions (FR-053, DESIGN_SYSTEM §7.6). The server enforces every rule; this panel
 * only shows what the server says the user may do and why not. Approval needs a reason, the
 * statement and the password (re-authentication); there is no shortcut for it.
 *
 * Accessibility (WCAG 2.2 pass): errors are listed in a summary that takes focus, each item
 * links to its field and the field is marked `aria-invalid` (3.3.1, 3.3.3); after a decision
 * the form disappears, so focus moves to the confirmation instead of the body (2.4.3); the
 * approval form carries the signed-in username for password managers (3.3.8).
 */
export function ReviewPanel({
  detail,
  pid,
  onChange,
  username,
}: {
  detail: AnalysisDetail;
  pid: string;
  onChange: (d: AnalysisDetail) => void;
  /** The signed-in user's login name, for password managers (hidden field). */
  username?: string | undefined;
}) {
  const t = useT();
  const errorText = useErrorText();
  const { actions, policy, summary } = detail;
  const [reason, setReason] = useState("");
  const [password, setPassword] = useState("");
  const [statement, setStatement] = useState(false);
  const [backReason, setBackReason] = useState("");
  const [errors, setErrors] = useState<ErrorItem[]>([]);
  const [busy, setBusy] = useState<Action | null>(null);
  const [done, setDone] = useState<string | null>(null);
  // Bumped on every error report, so the summary takes focus after the
  // render that shows it (also after the busy state clears), not before.
  const [errorRound, setErrorRound] = useState(0);
  const summaryRef = useRef<HTMLDivElement>(null);
  const doneRef = useRef<HTMLParagraphElement>(null);
  const id = useId();
  const fieldId = (f: Field) => `${id}-${f}`;
  const invalid = (f: Field) => errors.some((e) => e.field === f) || undefined;

  function showErrors(codes: string[], sendBack: boolean) {
    setErrors(
      codes.map((code) => ({ code, text: errorText(code), field: fieldOf(code, sendBack) })),
    );
    setErrorRound((n) => n + 1);
  }

  useEffect(() => {
    if (errorRound > 0 && busy === null) summaryRef.current?.focus();
  }, [errorRound, busy]);

  function goTo(e: MouseEvent, f: Field) {
    // In-page link without changing the hash (the hash is the route).
    e.preventDefault();
    document.getElementById(fieldId(f))?.focus();
  }

  async function act(
    action: Action,
    body: { reason?: string; password?: string; statement_confirmed?: boolean },
  ) {
    setBusy(action);
    setErrors([]);
    try {
      const d = await api.decide(pid, summary.id, { action, ...body });
      setPassword("");
      setReason("");
      setBackReason("");
      setStatement(false);
      setDone(t(`done-${action}`));
      onChange(d);
      // The form or button that had focus is gone: focus the confirmation (2.4.3).
      requestAnimationFrame(() => doneRef.current?.focus());
    } catch (err) {
      const codes =
        err instanceof ApiError
          ? err.violations.length > 0
            ? [...err.violations]
            : [err.code]
          : ["server.internal"];
      setPassword("");
      showErrors(codes, action === "reject" || action === "needs-analysis");
    } finally {
      setBusy(null);
    }
  }

  function approve(e: FormEvent) {
    e.preventDefault();
    const local: string[] = [];
    if (reason.trim().length < policy.min_reason_chars) local.push("reason.too-short");
    if (!statement) local.push("statement.unconfirmed");
    if (password === "") local.push("reauth.missing");
    if (local.length > 0) {
      showErrors(local, false);
      return;
    }
    void act("approve", { reason, password, statement_confirmed: true });
  }

  function sendBack(action: "reject" | "needs-analysis") {
    if (backReason.trim().length < policy.min_reason_chars) {
      showErrors(["reason.too-short"], true);
      return;
    }
    void act(action, { reason: backReason });
  }

  const blockedApprove =
    !actions.approve.allowed &&
    actions.approve.reason !== null &&
    summary.status === "in-review" &&
    actions.approve.reason !== "workflow.status";
  const nothing =
    !actions.submit.allowed &&
    !actions.approve.allowed &&
    !actions.reject.allowed &&
    !actions.needs_analysis.allowed;

  return (
    <section className="lp-card lp-review" aria-labelledby={`${id}-title`}>
      <h3 id={`${id}-title`}>{t("review-heading")}</h3>
      <p className="lp-note">
        {t("review-policy", {
          policy: `${policy.id}@${policy.version}`,
          role: t(`role-${policy.approver_role}`),
          min: policy.min_reason_chars,
        })}
      </p>
      {/* Polite live region present from the start; the confirmation also takes focus. */}
      <div role="status">
        {done !== null && (
          <p className="lp-success" tabIndex={-1} ref={doneRef}>
            <span aria-hidden="true">✓ </span>
            {done}
          </p>
        )}
      </div>
      {errors.length > 0 && (
        <div className="lp-error-summary" tabIndex={-1} ref={summaryRef} role="alert">
          <p className="lp-banner__title">{t("review-errors-title")}</p>
          <ul>
            {errors.map((e) => (
              <li key={e.code}>
                {e.field === null ? (
                  e.text
                ) : (
                  <a href={`#${fieldId(e.field)}`} onClick={(ev) => goTo(ev, e.field as Field)}>
                    {e.text}
                  </a>
                )}
              </li>
            ))}
          </ul>
        </div>
      )}

      {actions.submit.allowed && (
        <div className="lp-review__block">
          <p className="lp-prose">{t("review-submit-intro")}</p>
          <button
            type="button"
            className="lp-button lp-button--primary"
            aria-busy={busy === "submit"}
            onClick={() => void act("submit", {})}
          >
            {t("action-submit")}
          </button>
        </div>
      )}

      {summary.status === "draft" && !actions.submit.allowed && (
        <p className="lp-prose">{t("review-waiting-submit")}</p>
      )}

      {blockedApprove && actions.approve.reason !== null && (
        <Banner kind="info" title={t("review-cannot-approve")}>
          <p>{errorText(actions.approve.reason)}</p>
        </Banner>
      )}

      {actions.approve.allowed && (
        <form className="lp-form lp-review__block" onSubmit={approve} noValidate>
          <h4>{t("approve-heading", { id: summary.id })}</h4>
          {username !== undefined && (
            // For password managers: the account the password below belongs to (3.3.8).
            <input
              type="text"
              name="username"
              autoComplete="username"
              value={username}
              readOnly
              hidden
            />
          )}
          <p className="lp-prose">{t("approve-what", { hash: detail.record_hash.slice(0, 12) })}</p>
          <div className="lp-field">
            <label htmlFor={`${id}-reason`}>
              {t("approve-reason")} {t("required")}
            </label>
            <textarea
              id={`${id}-reason`}
              className="lp-input lp-textarea"
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              aria-describedby={`${id}-reason-help`}
              aria-invalid={invalid("reason")}
              rows={3}
            />
            <p id={`${id}-reason-help`} className="lp-note">
              {t("approve-reason-help", { min: policy.min_reason_chars, n: reason.trim().length })}
            </p>
          </div>
          <div className="lp-check">
            <input
              id={`${id}-statement`}
              type="checkbox"
              checked={statement}
              onChange={(e) => setStatement(e.target.checked)}
              aria-invalid={invalid("statement")}
            />
            <label htmlFor={`${id}-statement`}>{t("approve-statement")}</label>
          </div>
          <div className="lp-field">
            <label htmlFor={`${id}-password`}>
              {t("approve-password")} {t("required")}
            </label>
            <input
              id={`${id}-password`}
              className="lp-input"
              type="password"
              autoComplete="current-password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              aria-describedby={`${id}-password-help`}
              aria-invalid={invalid("password")}
            />
            <p id={`${id}-password-help`} className="lp-note">
              {t("approve-password-help")}
            </p>
          </div>
          <button
            type="submit"
            className="lp-button lp-button--primary"
            aria-busy={busy === "approve"}
          >
            {t("action-approve")}
          </button>
        </form>
      )}

      {(actions.reject.allowed || actions.needs_analysis.allowed) && (
        <div className="lp-form lp-review__block">
          <h4>{t("sendback-heading")}</h4>
          <div className="lp-field">
            <label htmlFor={`${id}-back`}>
              {t("sendback-reason")} {t("required")}
            </label>
            <textarea
              id={`${id}-back`}
              className="lp-input lp-textarea"
              value={backReason}
              onChange={(e) => setBackReason(e.target.value)}
              aria-invalid={invalid("back")}
              rows={2}
            />
          </div>
          <div className="lp-button-row">
            {actions.needs_analysis.allowed && (
              <button
                type="button"
                className="lp-button"
                aria-busy={busy === "needs-analysis"}
                onClick={() => sendBack("needs-analysis")}
              >
                {t("action-needs-analysis")}
              </button>
            )}
            {actions.reject.allowed && (
              <button
                type="button"
                className="lp-button lp-button--danger"
                aria-busy={busy === "reject"}
                onClick={() => sendBack("reject")}
              >
                {t("action-reject")}
              </button>
            )}
          </div>
        </div>
      )}

      {nothing && !blockedApprove && done === null && summary.status !== "draft" && (
        <p className="lp-prose">{t(`review-final-${summary.status}`)}</p>
      )}
    </section>
  );
}
