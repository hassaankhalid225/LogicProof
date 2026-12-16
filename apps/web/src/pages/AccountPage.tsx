import { type FormEvent, useId, useState } from "react";
import { ApiError, api, ssoStartUrl } from "../api/client";
import type { UserInfo } from "../api/types";
import { Banner } from "../components/Banner";
import { PageHeader } from "../components/PageHeader";
import { useErrorText, useT } from "../i18n/useT";
import { useSso } from "../sso";

/**
 * The signed-in user's own password (M8 review F-05, F-11). The current password is checked by
 * the server with the login lockout; the change is audited and ends the user's other
 * sessions. Password fields are cleared after every attempt.
 *
 * Single sign-on (ADR-0041): shows whether the account is linked to the identity provider and
 * offers to link it (a sign-in at the provider). An account without a local password (created
 * from a sign-in request) has no password form.
 */
export function AccountPage({ user }: { user: UserInfo }) {
  const t = useT();
  const errorText = useErrorText();
  const id = useId();
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [confirm, setConfirm] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  const [invalid, setInvalid] = useState<ReadonlySet<string>>(new Set());
  const { provider } = useSso();
  const hasPassword = user.has_password !== false;

  async function submit(e: FormEvent) {
    e.preventDefault();
    setDone(false);
    const body = { current_password: current, new_password: next };
    const same = next === confirm;
    setCurrent("");
    setNext("");
    setConfirm("");
    const missing = [
      ...(body.current_password === "" ? ["current"] : []),
      ...(body.new_password === "" ? ["new"] : []),
    ];
    setInvalid(new Set(missing));
    if (missing.length > 0) {
      const labels: Record<string, string> = {
        current: t("account-password-current"),
        new: t("account-password-new"),
      };
      setError(t("error-fields-missing", { fields: missing.map((m) => labels[m]).join(", ") }));
      return;
    }
    if (!same) {
      setInvalid(new Set(["new", "confirm"]));
      setError(errorText("input.password-mismatch"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await api.changePassword(body);
      setDone(true);
    } catch (err) {
      setError(errorText(err instanceof ApiError ? err.code : "server.internal"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="lp-main" id="main" tabIndex={-1}>
      <PageHeader title={t("account-heading")} intro={t("account-intro")} />
      {user.password_set_by_other && !done && (
        <Banner kind="warning" title={t("account-password-by-other")} />
      )}
      {provider !== null && (
        <section className="lp-card" aria-labelledby={`${id}-sso-title`}>
          <h3 id={`${id}-sso-title`}>{t("account-sso-heading")}</h3>
          {user.sso_linked ? (
            <p className="lp-prose">{t("account-sso-linked", { provider })}</p>
          ) : (
            <>
              <p className="lp-prose">{t("account-sso-not-linked", { provider })}</p>
              <p>
                <a className="lp-button" href={ssoStartUrl("link")}>
                  {t("account-sso-link", { provider })}
                </a>
              </p>
            </>
          )}
          {!hasPassword && <p className="lp-note">{t("account-sso-no-password", { provider })}</p>}
        </section>
      )}
      {hasPassword && (
        <section className="lp-card" aria-labelledby={`${id}-title`}>
          <h3 id={`${id}-title`}>{t("account-password-heading")}</h3>
          <p className="lp-prose">{t("account-password-intro")}</p>
          {error !== null && <Banner kind="danger" title={error} live id={`${id}-error`} />}
          <div aria-live="polite">
            {done && <Banner kind="success" title={t("account-password-changed")} />}
          </div>
          <form className="lp-form" onSubmit={submit} noValidate>
            <input
              type="text"
              name="username"
              autoComplete="username"
              value={user.username}
              readOnly
              hidden
            />
            <div className="lp-field">
              <label htmlFor={`${id}-current`}>
                {t("account-password-current")} {t("required")}
              </label>
              <input
                id={`${id}-current`}
                aria-invalid={invalid.has("current") || undefined}
                aria-errormessage={invalid.has("current") ? `${id}-error` : undefined}
                type="password"
                className="lp-input"
                value={current}
                onChange={(e) => setCurrent(e.target.value)}
                autoComplete="current-password"
              />
            </div>
            <div className="lp-field">
              <label htmlFor={`${id}-new`}>
                {t("account-password-new")} {t("required")}
              </label>
              <input
                id={`${id}-new`}
                aria-invalid={invalid.has("new") || undefined}
                aria-errormessage={invalid.has("new") ? `${id}-error` : undefined}
                type="password"
                className="lp-input"
                value={next}
                onChange={(e) => setNext(e.target.value)}
                aria-describedby={`${id}-help`}
                autoComplete="new-password"
              />
              <p id={`${id}-help`} className="lp-note">
                {t("account-password-help")}
              </p>
            </div>
            <div className="lp-field">
              <label htmlFor={`${id}-confirm`}>
                {t("user-create-password-confirm")} {t("required")}
              </label>
              <input
                id={`${id}-confirm`}
                aria-invalid={invalid.has("confirm") || undefined}
                aria-errormessage={invalid.has("confirm") ? `${id}-error` : undefined}
                type="password"
                className="lp-input"
                value={confirm}
                onChange={(e) => setConfirm(e.target.value)}
                autoComplete="new-password"
              />
            </div>
            <p>
              <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
                {busy ? t("account-password-busy") : t("account-password-submit")}
              </button>
            </p>
          </form>
        </section>
      )}
    </main>
  );
}
