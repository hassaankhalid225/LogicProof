import { type FormEvent, useId, useState } from "react";
import { ApiError, api } from "../api/client";
import type { SessionInfo } from "../api/types";
import { Banner } from "../components/Banner";
import { useErrorText, useT } from "../i18n/useT";

/** Local-account login (ADR-0011). SSO is shown as not configured (stub, no network call). */
export function LoginPage({ onLogin }: { onLogin: (s: SessionInfo) => void }) {
  const t = useT();
  const errorText = useErrorText();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const userId = useId();
  const pwId = useId();

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (username.trim() === "" || password === "") {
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
      {error !== null && <Banner kind="danger" title={error} live />}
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
            required
          />
        </div>
        <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
          {busy ? t("login-busy") : t("login-submit")}
        </button>
      </form>
      <p className="lp-note">{t("login-sso-not-configured")}</p>
    </main>
  );
}
