import { type FormEvent, useId, useState } from "react";
import { ApiError, api, ssoStartUrl } from "../api/client";
import type { SessionInfo } from "../api/types";
import { Banner } from "../components/Banner";
import { useErrorText, useT } from "../i18n/useT";
import { useSso } from "../sso";

/**
 * Sign-in (ADR-0011 option A): local accounts always; "Sign in with <provider>" when the server
 * has single sign-on configured (ADR-0041). The single sign-on link is a top-level navigation
 * to the server, which sends the browser to the provider and back.
 */
export function LoginPage({
  onLogin,
  expired = false,
}: {
  onLogin: (s: SessionInfo) => void;
  /** The previous session ended (idle or absolute timeout, or signed out elsewhere). */
  expired?: boolean;
}) {
  const t = useT();
  const errorText = useErrorText();
  const { provider } = useSso();
  const ssoHelpId = useId();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Fields found empty on the last attempt (3.3.1: the field in error is identified).
  const [invalid, setInvalid] = useState({ username: false, password: false });
  const userId = useId();
  const pwId = useId();
  const errorId = useId();

  async function submit(e: FormEvent) {
    e.preventDefault();
    const empty = { username: username.trim() === "", password: password === "" };
    setInvalid(empty);
    if (empty.username || empty.password) {
      setError(errorText("login.missing"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const s = await api.login(username.trim(), password);
      setPassword("");
      onLogin(s);
    } catch (err) {
      setError(errorText(err instanceof ApiError ? err.code : "server.internal"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="lp-main lp-main--narrow" id="main" tabIndex={-1}>
      <h2>{t("login-heading")}</h2>
      <p className="lp-prose">{t("login-intro")}</p>
      {expired && error === null && <Banner kind="info" title={errorText("auth.expired")} />}
      {error !== null && <Banner kind="danger" title={error} live id={errorId} />}
      {provider !== null && (
        <div className="lp-card lp-sso-login">
          <p>
            <a
              className="lp-button lp-button--primary"
              href={ssoStartUrl("login")}
              aria-describedby={ssoHelpId}
            >
              {t("login-sso", { provider })}
            </a>
          </p>
          <p id={ssoHelpId} className="lp-note">
            {t("login-sso-help", { provider })}
          </p>
          <p className="lp-prose">{t("login-sso-or")}</p>
        </div>
      )}
      <form className="lp-card lp-form" onSubmit={submit} noValidate>
        <div className="lp-field">
          <label htmlFor={userId}>{t("login-username")}</label>
          <input
            id={userId}
            className="lp-input"
            name="username"
            autoComplete="username"
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            aria-invalid={invalid.username || undefined}
            aria-describedby={invalid.username && error !== null ? errorId : undefined}
            required
          />
        </div>
        <div className="lp-field">
          <label htmlFor={pwId}>{t("login-password")}</label>
          <input
            id={pwId}
            className="lp-input"
            name="password"
            type="password"
            autoComplete="current-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            aria-invalid={invalid.password || undefined}
            aria-describedby={invalid.password && error !== null ? errorId : undefined}
            required
          />
        </div>
        <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
          {busy ? t("login-busy") : t("login-submit")}
        </button>
      </form>
    </main>
  );
}
