import { type FormEvent, useCallback, useEffect, useId, useState } from "react";
import { ApiError, api } from "../api/client";
import type { UserInfo } from "../api/types";
import { Banner } from "../components/Banner";
import { useErrorText, useT } from "../i18n/useT";

type Form = { username: string; display_name: string; admin: boolean };
const EMPTY: Form = { username: "", display_name: "", admin: false };

/**
 * Accounts (administrators only): the list and a form to add a local account. The initial
 * password is entered twice in password fields, sent once over the same-origin API, cleared
 * from the form after every attempt and never shown again (the server stores Argon2id only).
 */
export function AdminUsersPage() {
  const t = useT();
  const errorText = useErrorText();
  const [users, setUsers] = useState<UserInfo[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [form, setForm] = useState<Form>(EMPTY);
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [busy, setBusy] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [created, setCreated] = useState<string | null>(null);
  const id = useId();

  const load = useCallback(() => {
    api
      .users()
      .then(setUsers)
      .catch((e: unknown) =>
        setLoadError(errorText(e instanceof ApiError ? e.code : "server.internal")),
      );
  }, [errorText]);

  useEffect(load, [load]);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setCreated(null);
    if (form.username.trim() === "" || form.display_name.trim() === "" || password === "") {
      setFormError(errorText("input.missing"));
      return;
    }
    if (password !== confirm) {
      setPassword("");
      setConfirm("");
      setFormError(errorText("input.password-mismatch"));
      return;
    }
    setBusy(true);
    setFormError(null);
    const secret = password;
    // The password leaves the form state before the request completes.
    setPassword("");
    setConfirm("");
    try {
      const u = await api.createUser({
        username: form.username.trim(),
        display_name: form.display_name.trim(),
        password: secret,
        admin: form.admin,
      });
      setForm(EMPTY);
      setCreated(t("user-created", { username: u.username }));
      load();
    } catch (err) {
      setFormError(errorText(err instanceof ApiError ? err.code : "server.internal"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="lp-main" id="main" tabIndex={-1}>
      <h2>{t("users-heading")}</h2>
      <p className="lp-prose">{t("users-intro")}</p>
      {loadError !== null && <Banner kind="danger" title={loadError} live />}
      {users === null && loadError === null && (
        <p className="lp-note" aria-busy="true">
          {t("loading")}
        </p>
      )}
      {users !== null && (
        <div className="lp-table-wrap">
          <table className="lp-table">
            <caption>{t("users-caption")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("col-username")}</th>
                <th scope="col">{t("col-display-name")}</th>
                <th scope="col">{t("col-admin")}</th>
              </tr>
            </thead>
            <tbody>
              {users.map((u) => (
                <tr key={u.actor_id}>
                  <th scope="row">
                    <span className="lp-code">{u.username}</span>
                  </th>
                  <td>{u.display_name}</td>
                  <td>{u.admin ? t("yes") : t("no")}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      <section className="lp-card" aria-labelledby={`${id}-title`}>
        <h3 id={`${id}-title`}>{t("user-create-heading")}</h3>
        {formError !== null && <Banner kind="danger" title={formError} live />}
        {/* Polite live region present from the start, so the success message is announced. */}
        <div aria-live="polite">
          {created !== null && <Banner kind="success" title={created} />}
        </div>
        <form className="lp-form" onSubmit={submit} noValidate autoComplete="off">
          <div className="lp-field">
            <label htmlFor={`${id}-username`}>
              {t("user-create-username")} {t("required")}
            </label>
            <input
              id={`${id}-username`}
              name="new-username"
              className="lp-input lp-code"
              value={form.username}
              onChange={(e) => setForm({ ...form, username: e.target.value })}
              aria-describedby={`${id}-username-help`}
              autoComplete="off"
              spellCheck={false}
              autoCapitalize="none"
              maxLength={64}
            />
            <p id={`${id}-username-help`} className="lp-note">
              {t("user-create-username-help")}
            </p>
          </div>
          <div className="lp-field">
            <label htmlFor={`${id}-display`}>
              {t("user-create-display-name")} {t("required")}
            </label>
            <input
              id={`${id}-display`}
              name="display-name"
              className="lp-input"
              value={form.display_name}
              onChange={(e) => setForm({ ...form, display_name: e.target.value })}
              autoComplete="off"
              maxLength={120}
            />
          </div>
          <div className="lp-field">
            <label htmlFor={`${id}-password`}>
              {t("user-create-password")} {t("required")}
            </label>
            <input
              id={`${id}-password`}
              name="new-password"
              type="password"
              className="lp-input"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              aria-describedby={`${id}-password-help`}
              autoComplete="new-password"
            />
            <p id={`${id}-password-help`} className="lp-note">
              {t("user-create-password-help")}
            </p>
          </div>
          <div className="lp-field">
            <label htmlFor={`${id}-confirm`}>
              {t("user-create-password-confirm")} {t("required")}
            </label>
            <input
              id={`${id}-confirm`}
              name="confirm-password"
              type="password"
              className="lp-input"
              value={confirm}
              onChange={(e) => setConfirm(e.target.value)}
              autoComplete="new-password"
            />
          </div>
          <div className="lp-check">
            <input
              id={`${id}-admin`}
              type="checkbox"
              checked={form.admin}
              onChange={(e) => setForm({ ...form, admin: e.target.checked })}
            />
            <label htmlFor={`${id}-admin`}>{t("user-create-admin")}</label>
          </div>
          <p>
            <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
              {busy ? t("user-create-busy") : t("user-create-submit")}
            </button>
          </p>
        </form>
      </section>
    </main>
  );
}
