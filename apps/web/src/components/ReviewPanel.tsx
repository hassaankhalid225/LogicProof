import {
  type FormEvent,
  type MouseEvent,
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
} from "react";
import { ApiError, api, ssoStartUrl } from "../api/client";
import type { Action, AnalysisDetail } from "../api/types";
import { useDraft } from "../drafts";
import { useErrorText, useT } from "../i18n/useT";
import { useSso } from "../sso";
import { Banner } from "./Banner";
import { useConfirm } from "./ConfirmDialog";
import {
  DraftNote,
  FindingsProgress,
  findingAnchor,
  focusFinding,
  SentenceCount,
} from "./Findings";

type Field = "reason" | "statement" | "password" | "back";

/** The field an error code is about, for the link in the error summary. */
function fieldOf(code: string, sendBack: boolean): Field | null {
  if (code.startsWith("reason.")) return sendBack ? "back" : "reason";
  if (code === "statement.unconfirmed") return "statement";
  if (code.startsWith("reauth.")) return "password";
  return null;
}

type ErrorItem = {
  code: string;
  text: string;
  field: Field | null;
  /** For `disposition.missing`: the blocking findings without a disposition. */
  findings?: readonly string[];
};

/**
 * Review actions (FR-053, DESIGN_SYSTEM §7.6). The server enforces every rule; this panel
 * only shows what the server says the user may do and why not. Approval needs a reason, the
 * statement and the password (re-authentication); there is no shortcut for it.
 *
 * Accessibility (WCAG 2.2 pass): errors are listed in a summary that takes focus, each item
 * links to its field and the field is marked `aria-invalid` (3.3.1, 3.3.3); after a decision
 * the form disappears, so focus moves to the confirmation instead of the body (2.4.3); the
 * approval form carries the signed-in username for password managers (3.3.8).
 *
 * Single sign-on sessions (ADR-0041) re-authenticate at the identity provider instead of with
 * a password: a link opens the provider in a new tab (`prompt=login`), and the form polls the
 * server until the fresh sign-in is recorded; it counts for one approval within 5 minutes.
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
  const { authMethod, provider } = useSso();
  const sso = authMethod === "sso";
  const providerName = provider ?? t("sso-provider-fallback");
  const [fresh, setFresh] = useState(false);
  const [polling, setPolling] = useState(false);
  const confirm = useConfirm();
  // Reasons are kept on this device until sent (ADR-0049); the password never is.
  const reasonDraft = useDraft([pid, summary.id, "approve-reason"]);
  const backDraft = useDraft([pid, summary.id, "sendback-reason"]);
  const reason = reasonDraft.value;
  const setReason = reasonDraft.set;
  const backReason = backDraft.value;
  const setBackReason = backDraft.set;
  const [password, setPassword] = useState("");
  const [statement, setStatement] = useState(false);
  const [errors, setErrors] = useState<ErrorItem[]>([]);
  const [busy, setBusy] = useState<Action | null>(null);
  const [done, setDone] = useState<string | null>(null);
  // Bumped on every error report, so the summary takes focus after the
  // render that shows it (also after the busy state clears), not before.
  const [errorRound, setErrorRound] = useState(0);
  // Bumped on every successful decision, so the confirmation takes focus after the render
  // that shows it and after the busy state clears (2.4.3), not in a frame that may run first.
  const [doneRound, setDoneRound] = useState(0);
  const summaryRef = useRef<HTMLDivElement>(null);
  const doneRef = useRef<HTMLParagraphElement>(null);
  const id = useId();
  const fieldId = (f: Field) => `${id}-${f}`;
  const invalid = (f: Field) => errors.some((e) => e.field === f) || undefined;

  function showErrors(codes: string[], sendBack: boolean, findings: readonly string[] = []) {
    setErrors(
      codes.map((code) => ({
        code,
        text: errorText(code),
        field: fieldOf(code, sendBack),
        ...(code === "disposition.missing" ? { findings } : {}),
      })),
    );
    setErrorRound((n) => n + 1);
  }

  useEffect(() => {
    if (errorRound > 0 && busy === null) summaryRef.current?.focus();
  }, [errorRound, busy]);

  useEffect(() => {
    if (doneRound > 0 && busy === null) doneRef.current?.focus();
  }, [doneRound, busy]);
  const checkFresh = useCallback(async (): Promise<boolean> => {
    try {
      const r = await api.reauthStatus();
      setFresh(r.fresh);
      return r.fresh;
    } catch {
      return false;
    }
  }, []);

  // A confirmed provider sign-in answers the re-authentication errors of an earlier attempt:
  // they must not stay next to the confirmation (other errors still hold).
  useEffect(() => {
    if (fresh)
      setErrors((es) =>
        es.some((e) => e.field === "password") ? es.filter((e) => e.field !== "password") : es,
      );
  }, [fresh]);

  const canApprove = actions.approve.allowed;
  // An SSO approver may come back from the provider's tab already confirmed.
  useEffect(() => {
    if (sso && canApprove) void checkFresh();
  }, [sso, canApprove, checkFresh]);

  // While the provider's tab is open: ask every 2 s (at most 10 minutes) and on focus.
  useEffect(() => {
    if (!sso || !polling) return;
    let rounds = 0;
    const timer = window.setInterval(() => {
      rounds += 1;
      void checkFresh().then((f) => {
        if (f || rounds >= 300) setPolling(false);
      });
    }, 2000);
    const onFocus = () => void checkFresh();
    window.addEventListener("focus", onFocus);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [sso, polling, checkFresh]);

  // A confirmation lapses after 5 minutes: ask again then.
  useEffect(() => {
    if (!sso || !fresh) return;
    const timer = window.setTimeout(() => void checkFresh(), 300_000);
    return () => window.clearTimeout(timer);
  }, [sso, fresh, checkFresh]);

  function goTo(e: MouseEvent, f: Field) {
    // In-page link without changing the hash (the hash is the route).
    e.preventDefault();
    document.getElementById(fieldId(f))?.focus();
  }

  async function act(
    action: Action,
    body: {
      reason?: string;
      password?: string;
      statement_confirmed?: boolean;
      dispositions_sha256?: string;
    },
  ) {
    setBusy(action);
    setErrors([]);
    try {
      const d = await api.decide(pid, summary.id, { action, ...body });
      // Nothing of an earlier attempt stays next to the confirmation.
      setErrors([]);
      setPassword("");
      setReason("");
      setBackReason("");
      reasonDraft.clear();
      backDraft.clear();
      setStatement(false);
      setDone(t(`done-${action}`));
      onChange(d);
      // The form or button that had focus is gone: focus the confirmation (2.4.3).
      setDoneRound((n) => n + 1);
    } catch (err) {
      const raw =
        err instanceof ApiError
          ? err.violations.length > 0
            ? [...err.violations]
            : [err.code]
          : ["server.internal"];
      // The server answers reauth.failed for both methods; say what an SSO session needs.
      const codes = sso ? raw.map((c) => (c === "reauth.failed" ? "reauth.sso-failed" : c)) : raw;
      setPassword("");
      // The server used up (or found stale) the confirmation at the provider.
      if (sso && action === "approve") void checkFresh();
      showErrors(
        codes,
        action === "reject" || action === "needs-analysis",
        err instanceof ApiError ? err.findings : [],
      );
    } finally {
      setBusy(null);
    }
  }

  async function approve(e: FormEvent) {
    e.preventDefault();
    setDone(null);
    const local: string[] = [];
    if (reason.trim().length < policy.min_reason_chars) local.push("reason.too-short");
    if (!statement) local.push("statement.unconfirmed");
    if (sso ? !fresh : password === "") local.push(sso ? "reauth.sso-missing" : "reauth.missing");
    if (local.length > 0) {
      showErrors(local, false);
      return;
    }
    // Say what happens before it happens (ADR-0049); Escape or Cancel changes nothing.
    const ok = await confirm({
      title: t("confirm-approve-title", { id: summary.id }),
      body: [
        t("confirm-approve-body", { hash: detail.record_hash.slice(0, 12) }),
        t("confirm-approve-after"),
      ],
      confirmLabel: t("confirm-approve-ok"),
    });
    if (!ok) return;
    // The disposition list the approver saw: the server refuses to sign another (ADR-0034).
    const seen = detail.findings_status?.dispositions_sha256;
    void act("approve", {
      reason,
      ...(sso ? {} : { password }),
      statement_confirmed: true,
      ...(seen !== undefined ? { dispositions_sha256: seen } : {}),
    });
  }

  async function sendBack(action: "reject" | "needs-analysis") {
    if (backReason.trim().length < policy.min_reason_chars) {
      showErrors(["reason.too-short"], true);
      return;
    }
    const ok = await confirm({
      title: t(`confirm-${action}-title`, { id: summary.id }),
      body: [t(`confirm-${action}-body`)],
      confirmLabel: t(`confirm-${action}-ok`),
      danger: action === "reject",
    });
    if (!ok) return;
    void act(action, { reason: backReason });
  }

  /** "Vendor compare difference: FB_Ghost" for a finding id (the id itself if unknown). */
  function subjectOf(fid: string): string {
    const f = detail.findings?.find((x) => x.id === fid);
    return f === undefined ? fid : `${t(`finding-source-${f.source}`)}: ${f.subject}`;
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
    <section className="lp-card lp-review" aria-labelledby="review-title">
      <h3 id="review-title" tabIndex={-1} data-shortcut="review">
        {t("review-heading")}
      </h3>
      <p className="lp-note">
        {t("review-policy", {
          policy: `${policy.id}@${policy.version}`,
          role: t(`role-${policy.approver_role}`),
          min: policy.min_reason_chars,
        })}
      </p>
      {policy.approver_may_disposition !== undefined && (
        <p className="lp-note">
          {t(
            policy.approver_may_disposition
              ? "review-policy-approver-dispositions-allowed"
              : "review-policy-approver-dispositions",
          )}
        </p>
      )}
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
                {e.findings !== undefined && e.findings.length > 0 && (
                  <ul>
                    {e.findings.map((fid) => (
                      <li key={fid}>
                        <a
                          href={`#${findingAnchor(fid)}`}
                          onClick={(ev) => {
                            ev.preventDefault();
                            focusFinding(fid);
                          }}
                        >
                          {subjectOf(fid)}
                        </a>
                      </li>
                    ))}
                  </ul>
                )}
              </li>
            ))}
          </ul>
        </div>
      )}

      {(summary.status === "draft" || summary.status === "in-review") && (
        <FindingsProgress detail={detail} showLink />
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
        <p className="lp-prose">
          {actions.submit.reason === "disposition.missing"
            ? errorText("disposition.missing")
            : t("review-waiting-submit")}
        </p>
      )}

      {blockedApprove && actions.approve.reason !== null && (
        <Banner kind="info" title={t("review-cannot-approve")}>
          <p>{errorText(actions.approve.reason)}</p>
        </Banner>
      )}

      {actions.approve.allowed && (
        <form className="lp-form lp-review__block" onSubmit={(e) => void approve(e)} noValidate>
          <h4>{t("approve-heading", { id: summary.id })}</h4>
          {username !== undefined && !sso && (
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
              aria-describedby={`${id}-reason-help ${id}-reason-count`}
              aria-invalid={invalid("reason")}
              rows={3}
            />
            <p id={`${id}-reason-help`} className="lp-note">
              {t("approve-reason-help", { min: policy.min_reason_chars })}
            </p>
            <SentenceCount
              id={`${id}-reason-count`}
              text={reason}
              min={policy.min_reason_chars}
              words={0}
            />
            <DraftNote draft={reasonDraft} />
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
          {sso ? (
            <fieldset className="lp-fieldset lp-sso-reauth" aria-describedby={`${id}-sso-help`}>
              <legend>{t("approve-sso-heading")}</legend>
              <p id={`${id}-sso-help`} className="lp-note">
                {t("approve-sso-help", { provider: providerName })}
              </p>
              <p className="lp-button-row">
                <a
                  id={`${id}-password`}
                  className="lp-button"
                  href={ssoStartUrl("reauth")}
                  target="_blank"
                  rel="noopener noreferrer"
                  aria-invalid={invalid("password")}
                  onClick={() => setPolling(true)}
                >
                  {t("approve-sso-confirm", { provider: providerName })}
                  <span className="lp-visually-hidden"> {t("approve-sso-new-tab")}</span>
                </a>
                <button type="button" className="lp-button" onClick={() => void checkFresh()}>
                  {t("approve-sso-check")}
                </button>
              </p>
              <p role="status" className={fresh ? "lp-success" : "lp-note"}>
                {fresh ? (
                  <>
                    <span aria-hidden="true">✓ </span>
                    {t("approve-sso-fresh", { provider: providerName })}
                  </>
                ) : (
                  t("approve-sso-waiting", { provider: providerName })
                )}
              </p>
            </fieldset>
          ) : (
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
          )}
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
              aria-describedby={`${id}-back-help ${id}-back-count`}
              aria-invalid={invalid("back")}
              rows={2}
            />
            <p id={`${id}-back-help`} className="lp-note">
              {t("sendback-reason-help", { min: policy.min_reason_chars })}
            </p>
            <SentenceCount
              id={`${id}-back-count`}
              text={backReason}
              min={policy.min_reason_chars}
              words={0}
            />
            <DraftNote draft={backDraft} />
          </div>
          <div className="lp-button-row">
            {actions.needs_analysis.allowed && (
              <button
                type="button"
                className="lp-button"
                aria-busy={busy === "needs-analysis"}
                onClick={() => void sendBack("needs-analysis")}
              >
                {t("action-needs-analysis")}
              </button>
            )}
            {actions.reject.allowed && (
              <button
                type="button"
                className="lp-button lp-button--danger"
                aria-busy={busy === "reject"}
                onClick={() => void sendBack("reject")}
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
