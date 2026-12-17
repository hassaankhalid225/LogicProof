import { type FormEvent, type KeyboardEvent, useId, useRef, useState } from "react";
import { ApiError, api, ssoStartUrl } from "../api/client";
import type { SessionInfo } from "../api/types";
import { Banner } from "../components/Banner";
import { useErrorText, useT } from "../i18n/useT";
import { useSso } from "../sso";

/**
 * What to do when signing in does not work (ADR-0052). The numbers are the server's fixed
 * limits (`lp-auth`: 5 failed attempts lock an account for 5 minutes; sessions end after
 * 30 minutes without activity and after 12 hours). Also shown on the Help page.
 */
export function SignInHelp() {
  const t = useT();
  const { provider } = useSso();
  return (
    <ul className="lp-list lp-login__help">
      <li>{t("login-help-password")}</li>
      <li>{t("login-help-locked", { attempts: 5, minutes: 5 })}</li>
      <li>{t("login-help-session", { idle: 30, hours: 12 })}</li>
      {provider !== null && <li>{t("login-help-sso", { provider })}</li>}
      <li>{t("login-help-cookie")}</li>
    </ul>
  );
}

/**
 * Sign-in (ADR-0011 option A): local accounts always; "Sign in with <provider>" when the server
 * has single sign-on configured (ADR-0041). The single sign-on link is a top-level navigation
 * to the server, which sends the browser to the provider and back.
 *
 * Structure (ADR-0052 A-26): one card with the heading, the reason the page is shown (session
 * ended), the error summary, single sign-on first when configured, then the local form with
 * an error per field, a Caps Lock note and a "Show password" toggle; beside it, what to do
 * when signing in does not work.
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
  const [show, setShow] = useState(false);
  const [caps, setCaps] = useState(false);
  // Fields found empty on the last attempt (3.3.1: the field in error is identified).
  const [invalid, setInvalid] = useState({ username: false, password: false });
  const userId = useId();
  const pwId = useId();
  const errorId = useId();
  const headingId = useId();
  const helpId = useId();
  const userRef = useRef<HTMLInputElement>(null);
  const pwRef = useRef<HTMLInputElement>(null);

  async function submit(e: FormEvent) {
    e.preventDefault();
    const empty = { username: username.trim() === "", password: password === "" };
    setInvalid(empty);
    if (empty.username || empty.password) {
      setError(errorText("login.missing"));
      (empty.username ? userRef : pwRef).current?.focus();
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const s = await api.login(username.trim(), password);
      setPassword("");
      onLogin(s);
    } catch (err) {
      const code = err instanceof ApiError ? err.code : "server.internal";
      setError(errorText(code));
      if (code === "auth.invalid") {
        // Wrong username or password: type the password again (the username stays).
        setPassword("");
        pwRef.current?.focus();
      }
    } finally {
      setBusy(false);
    }
  }

  const onPwKey = (e: KeyboardEvent<HTMLInputElement>) =>
    setCaps(e.getModifierState?.("CapsLock") === true);

  const fieldError = (which: "username" | "password") =>
    invalid[which] ? `${errorId}-${which}` : undefined;

  return (
    <main className="lp-main lp-main--login" id="main" tabIndex={-1}>
      <div className="lp-login">
        <section className="lp-card lp-login__card" aria-labelledby={headingId}>
          <h2 id={headingId}>{t("login-heading")}</h2>
          <p className="lp-prose">{t("login-intro")}</p>
          {expired && error === null && <Banner kind="info" title={errorText("auth.expired")} />}
          {error !== null && (
            <Banner kind="danger" title={error} live id={errorId}>
              {(invalid.username || invalid.password) && (
                <ul className="lp-list">
                  {invalid.username && (
                    <li>
                      <a href={`#${userId}`} onClick={focusField(userRef)}>
                        {t("login-username")}
                      </a>
                    </li>
                  )}
                  {invalid.password && (
                    <li>
                      <a href={`#${pwId}`} onClick={focusField(pwRef)}>
                        {t("login-password")}
                      </a>
                    </li>
                  )}
                </ul>
              )}
            </Banner>
          )}
          {provider !== null && (
            <div className="lp-sso-login">
              <p>
                <a
                  className="lp-button lp-button--primary lp-button--block"
                  href={ssoStartUrl("login")}
                  aria-describedby={ssoHelpId}
                >
                  {t("login-sso", { provider })}
                </a>
              </p>
              <p id={ssoHelpId} className="lp-note">
                {t("login-sso-help", { provider })}
              </p>
              <p className="lp-login__or">
                <span>{t("login-sso-or")}</span>
              </p>
            </div>
          )}
          <form className="lp-form lp-login__form" onSubmit={submit} noValidate>
            <div className="lp-field">
              <label htmlFor={userId}>{t("login-username")}</label>
              {invalid.username && (
                <p id={`${errorId}-username`} className="lp-field-error">
                  {t("login-username-missing")}
                </p>
              )}
              <input
                ref={userRef}
                id={userId}
                className="lp-input"
                name="username"
                autoComplete="username"
                autoCapitalize="none"
                spellCheck={false}
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                aria-invalid={invalid.username || undefined}
                aria-errormessage={fieldError("username")}
                aria-describedby={fieldError("username")}
                required
              />
            </div>
            <div className="lp-field">
              <label htmlFor={pwId}>{t("login-password")}</label>
              {invalid.password && (
                <p id={`${errorId}-password`} className="lp-field-error">
                  {t("login-password-missing")}
                </p>
              )}
              <div className="lp-login__pw">
                <input
                  ref={pwRef}
                  id={pwId}
                  className="lp-input"
                  name="password"
                  type={show ? "text" : "password"}
                  autoComplete="current-password"
                  autoCapitalize="none"
                  spellCheck={false}
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  onKeyDown={onPwKey}
                  onKeyUp={onPwKey}
                  onBlur={() => setCaps(false)}
                  aria-invalid={invalid.password || undefined}
                  aria-errormessage={fieldError("password")}
                  aria-describedby={
                    [fieldError("password"), caps ? `${pwId}-caps` : undefined]
                      .filter(Boolean)
                      .join(" ") || undefined
                  }
                  required
                />
                <button
                  type="button"
                  className="lp-button lp-button--ghost"
                  aria-pressed={show}
                  aria-controls={pwId}
                  onClick={() => setShow((v) => !v)}
                >
                  {t("login-show-password")}
                </button>
              </div>
              <p className="lp-note lp-login__caps" aria-live="polite">
                {caps && (
                  <span id={`${pwId}-caps`}>
                    <span aria-hidden="true">⇪ </span>
                    {t("login-caps-lock")}
                  </span>
                )}
              </p>
            </div>
            <button
              type="submit"
              className="lp-button lp-button--primary lp-button--block"
              aria-busy={busy}
            >
              {busy ? t("login-busy") : t("login-submit")}
            </button>
          </form>
        </section>
        <aside className="lp-login__aside" aria-labelledby={helpId}>
          <h3 id={helpId}>{t("login-help-heading")}</h3>
          <SignInHelp />
        </aside>
      </div>
    </main>
  );
}

/** An error-summary link that moves focus to its field (3.3.1, 2.4.3). */
function focusField(ref: React.RefObject<HTMLInputElement | null>) {
  return (e: React.MouseEvent) => {
    e.preventDefault();
    ref.current?.focus();
  };
}
