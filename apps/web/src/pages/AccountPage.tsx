import { type FormEvent, useCallback, useEffect, useId, useRef, useState } from "react";
import { ApiError, api, ssoStartUrl } from "../api/client";
import type { LinkedIdentities, LinkedIdentity, UserInfo } from "../api/types";
import { Banner } from "../components/Banner";
import { useConfirm } from "../components/ConfirmDialog";
import { PageHeader } from "../components/PageHeader";
import { Time } from "../components/Time";
import { useErrorText, useT } from "../i18n/useT";
import { useSso } from "../sso";

/**
 * The signed-in user's own password (M8 review F-05, F-11). The current password is checked by
 * the server with the login lockout; the change is audited and ends the user's other
 * sessions. Password fields are cleared after every attempt.
 *
 * Single sign-on (ADR-0041, ADR-0056 §2): lists the identities linked to the account, with how
 * and when each was linked, and lets the holder remove a link. Linking needs the password
 * first (fresh proof, single use, 5 minutes), then a sign-in at the provider. A password change
 * removes the link (the server says so in the audit log; the page says so here). An account
 * without a local password (created from a sign-in request) has no password form and cannot
 * remove its only link.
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
  const [linkEnded, setLinkEnded] = useState(false);
  const [invalid, setInvalid] = useState<ReadonlySet<string>>(new Set());
  const { provider } = useSso();
  const hasPassword = user.has_password !== false;
  const [links, setLinks] = useState<LinkedIdentities | "error" | null>(null);
  const loadLinks = useCallback(() => {
    api.ownSsoLinks().then(setLinks, () => setLinks("error"));
  }, []);
  useEffect(() => {
    if (provider !== null) loadLinks();
  }, [provider, loadLinks]);
  const wasLinked = links !== null && links !== "error" && links.identities.length > 0;

  async function submit(e: FormEvent) {
    e.preventDefault();
    setDone(false);
    setLinkEnded(false);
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
      setLinkEnded(wasLinked);
      if (provider !== null) loadLinks();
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
        <SsoLinks provider={provider} hasPassword={hasPassword} links={links} reload={loadLinks} />
      )}
      {hasPassword && (
        <section className="lp-card" aria-labelledby={`${id}-title`}>
          <h3 id={`${id}-title`}>{t("account-password-heading")}</h3>
          <p className="lp-prose">{t("account-password-intro")}</p>
          {wasLinked && provider !== null && (
            <p className="lp-note">{t("account-sso-password-ends-link", { provider })}</p>
          )}
          {error !== null && <Banner kind="danger" title={error} live id={`${id}-error`} />}
          <div aria-live="polite">
            {done && (
              <Banner kind="success" title={t("account-password-changed")}>
                {linkEnded && provider !== null && (
                  <p>{t("account-sso-ended-by-password", { provider })}</p>
                )}
              </Banner>
            )}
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

/**
 * The single sign-on card (ADR-0056 §2). Linking: the password is checked by the server (with
 * the login lockout) and grants one link start within 5 minutes; then the browser goes to the
 * provider. The password field is cleared after every attempt.
 */
function SsoLinks({
  provider,
  hasPassword,
  links,
  reload,
}: {
  provider: string;
  hasPassword: boolean;
  links: LinkedIdentities | "error" | null;
  reload: () => void;
}) {
  const t = useT();
  const errorText = useErrorText();
  const ask = useConfirm();
  const { authMethod } = useSso();
  const id = useId();
  const [proving, setProving] = useState(false);
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const passwordRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (proving) passwordRef.current?.focus();
  }, [proving]);

  async function prove(e: FormEvent) {
    e.preventDefault();
    const secret = password;
    setPassword("");
    setNotice(null);
    if (secret === "") {
      setError(errorText("reauth.missing"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await api.proveForSsoLink(secret);
      window.location.assign(ssoStartUrl("link"));
    } catch (err) {
      setError(errorText(err instanceof ApiError ? err.code : "server.internal"));
      setBusy(false);
    }
  }

  async function unlink(identity: LinkedIdentity) {
    const name = identity.provider ?? identity.issuer;
    const ok = await ask({
      title: t("account-sso-unlink-question", { provider: name }),
      body: [
        t("account-sso-unlink-body", { provider: name }),
        ...(authMethod === "sso" ? [t("account-sso-unlink-ends-session", { provider: name })] : []),
      ],
      confirmLabel: t("account-sso-unlink"),
      danger: true,
    });
    if (!ok) return;
    setError(null);
    setNotice(null);
    try {
      await api.unlinkOwnSso();
      if (authMethod === "sso") {
        // This session signed in with the link that is gone; the server ended it.
        window.location.assign("/");
        return;
      }
      setNotice(t("account-sso-unlinked", { provider: name }));
      reload();
    } catch (err) {
      setError(errorText(err instanceof ApiError ? err.code : "server.internal"));
    }
  }

  const identities = links !== null && links !== "error" ? links.identities : [];
  return (
    <section className="lp-card" aria-labelledby={`${id}-title`} aria-busy={links === null}>
      <h3 id={`${id}-title`}>{t("account-sso-heading")}</h3>
      {error !== null && <Banner kind="danger" title={error} live id={`${id}-error`} />}
      <div aria-live="polite">{notice !== null && <Banner kind="success" title={notice} />}</div>
      {links === null && <p>{t("loading")}</p>}
      {links === "error" && <Banner kind="danger" title={errorText("server.internal")} />}
      {identities.length > 0 && (
        <>
          <p className="lp-prose">{t("account-sso-linked", { provider })}</p>
          <ul className="lp-list" aria-label={t("account-sso-list")}>
            {identities.map((i) => {
              const name = i.provider ?? i.issuer;
              return (
                <li key={`${i.issuer} ${i.subject}`}>
                  <p>
                    <strong>{name}</strong>
                  </p>
                  <dl className="lp-meta">
                    <div>
                      <dt>{t("account-sso-issuer")}</dt>
                      <dd>
                        <code>{i.issuer}</code>
                      </dd>
                    </div>
                    <div>
                      <dt>{t("account-sso-subject")}</dt>
                      <dd>
                        <code>{i.subject}</code>
                      </dd>
                    </div>
                    <div>
                      <dt>{t("account-sso-linked-at")}</dt>
                      <dd>
                        <Time value={i.linked_at} />
                      </dd>
                    </div>
                    <div>
                      <dt>{t("account-sso-linked-by")}</dt>
                      <dd>{t(`account-sso-by-${i.linked_by}`)}</dd>
                    </div>
                  </dl>
                  {hasPassword && (
                    <p>
                      <button
                        type="button"
                        className="lp-button lp-button--danger"
                        aria-label={`${t("account-sso-unlink")}: ${name}`}
                        onClick={() => void unlink(i)}
                      >
                        {t("account-sso-unlink")}
                      </button>
                    </p>
                  )}
                </li>
              );
            })}
          </ul>
        </>
      )}
      {links !== null && links !== "error" && identities.length === 0 && (
        <>
          <p className="lp-prose">{t("account-sso-not-linked", { provider })}</p>
          {!proving ? (
            <p>
              <button
                type="button"
                className="lp-button"
                aria-expanded={false}
                aria-controls={`${id}-proof`}
                onClick={() => {
                  setNotice(null);
                  setProving(true);
                }}
              >
                {t("account-sso-link", { provider })}
              </button>
            </p>
          ) : (
            <form id={`${id}-proof`} className="lp-form" onSubmit={prove} noValidate>
              <p className="lp-prose">{t("account-sso-proof-intro", { provider })}</p>
              <div className="lp-field">
                <label htmlFor={`${id}-password`}>
                  {t("account-sso-proof-password")} {t("required")}
                </label>
                <input
                  ref={passwordRef}
                  id={`${id}-password`}
                  type="password"
                  className="lp-input"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  autoComplete="current-password"
                  aria-invalid={error !== null || undefined}
                  aria-errormessage={error !== null ? `${id}-error` : undefined}
                />
              </div>
              <p>
                <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
                  {t("account-sso-proof-submit", { provider })}
                </button>{" "}
                <button
                  type="button"
                  className="lp-button"
                  onClick={() => {
                    setProving(false);
                    setPassword("");
                    setError(null);
                  }}
                >
                  {t("confirm-cancel")}
                </button>
              </p>
            </form>
          )}
        </>
      )}
      {!hasPassword && <p className="lp-note">{t("account-sso-no-password", { provider })}</p>}
    </section>
  );
}
