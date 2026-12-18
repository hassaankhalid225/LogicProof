import { type FormEvent, useCallback, useEffect, useId, useState } from "react";
import { ApiError, api, downloads } from "../api/client";
import type { UserInfo } from "../api/types";
import { Banner } from "../components/Banner";
import { useConfirm } from "../components/ConfirmDialog";
import { DataTable } from "../components/DataTable";
import { LoadError, PageHeader, Skeleton } from "../components/PageHeader";
import { SsoRequests } from "../components/SsoRequests";
import { useErrorText, useT } from "../i18n/useT";
import { useSso } from "../sso";

type Form = { username: string; display_name: string; admin: boolean };
const EMPTY: Form = { username: "", display_name: "", admin: false };

type Notice = { kind: "success" | "danger"; text: string } | null;

/**
 * Accounts (administrators only): the list and a form to add a local account. The initial
 * password is entered twice in password fields, sent once over the same-origin API, cleared
 * from the form after every attempt and never shown again (the server stores Argon2id only).
 *
 * Account lifecycle (M8 review F-11): disable or enable an account, grant or remove the
 * administrator flag and reset a password; never for the signed-in admin's own account. Every
 * change is audited by the server and ends the account's sessions.
 *
 * Two-admin rule (ADR-0032 decision 6): making an account an administrator is a request
 * (`202`, `admin_requested_by`) that a second, independent administrator confirms with the
 * same action. Pending requests are listed with who asked; the requester sees no confirm
 * button for their own request.
 */
export function AdminUsersPage({
  me,
  twoAdminRule = false,
}: {
  me?: UserInfo;
  twoAdminRule?: boolean;
}) {
  const t = useT();
  const errorText = useErrorText();
  const ask = useConfirm();
  const [users, setUsers] = useState<UserInfo[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [form, setForm] = useState<Form>(EMPTY);
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [busy, setBusy] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [created, setCreated] = useState<string | null>(null);
  const [notice, setNotice] = useState<Notice>(null);
  const [resetUser, setResetUser] = useState("");
  const [resetPw, setResetPw] = useState("");
  const [resetConfirm, setResetConfirm] = useState("");
  const [resetError, setResetError] = useState<string | null>(null);
  const [resetDone, setResetDone] = useState<string | null>(null);
  // Fields found empty or wrong on the last attempt (3.3.1).
  const [invalid, setInvalid] = useState<ReadonlySet<string>>(new Set());
  const [resetInvalid, setResetInvalid] = useState<ReadonlySet<string>>(new Set());
  const id = useId();
  const { provider } = useSso();
  const nameOf = (actorId: string | null | undefined) => {
    if (actorId === null || actorId === undefined) return "";
    if (actorId === me?.actor_id) return t("user-you");
    return users?.find((u) => u.actor_id === actorId)?.display_name ?? actorId;
  };
  const pending = (users ?? []).filter((u) => !u.admin && u.admin_requested_by);

  const load = useCallback(() => {
    setLoadError(null);
    api
      .users()
      .then(setUsers)
      .catch((e: unknown) =>
        setLoadError(errorText(e instanceof ApiError ? e.code : "server.internal")),
      );
  }, [errorText]);

  useEffect(load, [load]);

  async function update(u: UserInfo, body: { disabled?: boolean; admin?: boolean }) {
    // Disabling an account or changing the administrator flag ends the account's sessions;
    // say so first (ADR-0049). Enabling is not confirmed: it restores, and is undone by Disable.
    const which =
      body.disabled === true
        ? "disable"
        : body.admin === false
          ? "revoke"
          : body.admin
            ? "grant"
            : null;
    if (which !== null) {
      const ok = await ask({
        title: t(`confirm-user-${which}-title`, { username: u.username }),
        body: [t(`confirm-user-${which}-body`), t("confirm-user-sessions")],
        confirmLabel: t(`confirm-user-${which}-ok`),
        danger: which !== "grant",
      });
      if (!ok) return;
    }
    setNotice(null);
    try {
      const after = await api.updateUser(u.username, body);
      // Under the two-admin rule a grant answers 202 with the request recorded.
      const text =
        body.admin === true && !after.admin && after.admin_requested_by
          ? t("user-admin-requested", { username: u.username })
          : body.admin === true && u.admin_requested_by && after.admin
            ? t("user-admin-confirmed", { username: u.username })
            : t("user-updated", { username: u.username });
      setNotice({ kind: "success", text });
      load();
    } catch (err) {
      setNotice({
        kind: "danger",
        text: errorText(err instanceof ApiError ? err.code : "server.internal"),
      });
    }
  }

  async function unlink(u: UserInfo) {
    const ok = await ask({
      title: t("confirm-user-unlink-title", { username: u.username }),
      body: [t("confirm-user-unlink-body")],
      confirmLabel: t("confirm-user-unlink-ok"),
      danger: true,
    });
    if (!ok) return;
    setNotice(null);
    try {
      await api.unlinkSso(u.username);
      setNotice({ kind: "success", text: t("users-sso-unlinked", { username: u.username }) });
      load();
    } catch (err) {
      setNotice({
        kind: "danger",
        text: errorText(err instanceof ApiError ? err.code : "server.internal"),
      });
    }
  }

  async function reset(e: FormEvent) {
    e.preventDefault();
    setResetDone(null);
    const missing = [
      ...(resetUser === "" ? ["user"] : []),
      ...(resetPw === "" ? ["password"] : []),
    ];
    setResetInvalid(new Set(missing));
    if (missing.length > 0) {
      const labels: Record<string, string> = {
        user: t("user-reset-person"),
        password: t("user-reset-password"),
      };
      setResetError(
        t("error-fields-missing", { fields: missing.map((m) => labels[m]).join(", ") }),
      );
      return;
    }
    const secret = resetPw;
    const same = resetPw === resetConfirm;
    setResetPw("");
    setResetConfirm("");
    if (!same) {
      setResetInvalid(new Set(["password", "confirm"]));
      setResetError(errorText("input.password-mismatch"));
      return;
    }
    setResetError(null);
    try {
      await api.resetPassword(resetUser, secret);
      setResetDone(t("user-reset-done", { username: resetUser }));
      setResetUser("");
      load();
    } catch (err) {
      setResetError(errorText(err instanceof ApiError ? err.code : "server.internal"));
    }
  }

  const others = (users ?? []).filter((u) => u.actor_id !== me?.actor_id);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setCreated(null);
    const missing = [
      ...(form.username.trim() === "" ? ["username"] : []),
      ...(form.display_name.trim() === "" ? ["display"] : []),
      ...(password === "" ? ["password"] : []),
    ];
    setInvalid(new Set(missing));
    if (missing.length > 0) {
      const labels: Record<string, string> = {
        username: t("user-create-username"),
        display: t("user-create-display-name"),
        password: t("user-create-password"),
      };
      setFormError(t("error-fields-missing", { fields: missing.map((m) => labels[m]).join(", ") }));
      return;
    }
    if (password !== confirm) {
      setPassword("");
      setConfirm("");
      setInvalid(new Set(["password", "confirm"]));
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
      setCreated(
        u.admin_requested_by
          ? `${t("user-created", { username: u.username })} ${t("user-created-admin-requested")}`
          : t("user-created", { username: u.username }),
      );
      load();
    } catch (err) {
      setFormError(errorText(err instanceof ApiError ? err.code : "server.internal"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="lp-main" id="main" tabIndex={-1}>
      <PageHeader
        title={t("users-heading")}
        intro={
          <>
            {t("users-intro")} {twoAdminRule ? t("users-two-admin-on") : t("users-two-admin-off")}
          </>
        }
      />
      {loadError !== null && <LoadError message={loadError} retry={load} />}
      {users === null && loadError === null && <Skeleton />}
      {users !== null && (
        <DataTable
          caption={t("users-caption")}
          rows={users}
          rowKey={(u) => u.actor_id}
          filterLabel={t("users-filter")}
          empty={<p className="lp-prose">{t("users-none")}</p>}
          columns={[
            {
              key: "username",
              header: t("col-username"),
              rowHeader: true,
              sort: (u) => u.username,
              cell: (u) => <span className="lp-code">{u.username}</span>,
            },
            {
              key: "name",
              header: t("col-display-name"),
              sort: (u) => u.display_name,
              cell: (u) => u.display_name,
            },
            {
              key: "admin",
              header: t("col-admin"),
              sort: (u) => (u.admin ? 0 : u.admin_requested_by ? 1 : 2),
              cell: (u) =>
                u.admin
                  ? t("yes")
                  : u.admin_requested_by
                    ? t("user-admin-pending", { name: nameOf(u.admin_requested_by) })
                    : t("no"),
            },
            {
              key: "status",
              header: t("col-account-status"),
              sort: (u) => (u.disabled ? 1 : 0),
              text: (u) => (u.disabled ? t("user-status-disabled") : t("user-status-active")),
              cell: (u) => (
                <>
                  {u.disabled ? t("user-status-disabled") : t("user-status-active")}
                  {u.password_set_by_other && (
                    <span className="lp-note"> · {t("user-password-by-other")}</span>
                  )}
                  {u.sso_linked && <span className="lp-note"> · {t("users-sso-linked")}</span>}
                </>
              ),
            },
            {
              key: "actions",
              header: t("col-account-actions"),
              cell: (u) => (
                <>
                  {u.actor_id === me?.actor_id ? (
                    <span className="lp-note">{t("user-is-you")}</span>
                  ) : (
                    <span className="lp-button-row">
                      <button
                        type="button"
                        className="lp-button"
                        aria-label={t(u.disabled ? "user-enable-for" : "user-disable-for", {
                          username: u.username,
                        })}
                        onClick={() => void update(u, { disabled: !u.disabled })}
                      >
                        {u.disabled ? t("user-enable") : t("user-disable")}
                      </button>
                      {u.admin_requested_by && u.admin_requested_by === me?.actor_id ? (
                        <span className="lp-note">{t("user-admin-requested-by-you")}</span>
                      ) : (
                        <button
                          type="button"
                          className="lp-button"
                          aria-label={t(
                            u.admin
                              ? "user-revoke-admin-for"
                              : u.admin_requested_by
                                ? "user-confirm-admin-for"
                                : "user-grant-admin-for",
                            { username: u.username },
                          )}
                          onClick={() => void update(u, { admin: !u.admin })}
                        >
                          {u.admin
                            ? t("user-revoke-admin")
                            : u.admin_requested_by
                              ? t("user-confirm-admin")
                              : t("user-grant-admin")}
                        </button>
                      )}
                      {u.sso_linked && (
                        <button
                          type="button"
                          className="lp-button"
                          aria-label={`${t("users-sso-unlink")}: ${u.username}`}
                          onClick={() => void unlink(u)}
                        >
                          {t("users-sso-unlink")}
                        </button>
                      )}
                    </span>
                  )}
                </>
              ),
            },
          ]}
        />
      )}
      <div aria-live="polite">
        {notice !== null && <Banner kind={notice.kind} title={notice.text} />}
      </div>

      {pending.length > 0 && (
        <section className="lp-card lp-pending" aria-labelledby={`${id}-pending`}>
          <h3 id={`${id}-pending`}>{t("user-pending-heading", { n: pending.length })}</h3>
          <p className="lp-prose">{t("user-pending-intro")}</p>
          <ul className="lp-list lp-list--cards">
            {pending.map((u) => (
              <li key={u.actor_id}>
                <p>
                  {t("user-pending-item", {
                    name: u.display_name,
                    username: u.username,
                    by: nameOf(u.admin_requested_by),
                  })}
                </p>
                {u.admin_requested_by === me?.actor_id ? (
                  <p className="lp-note">{t("user-admin-requested-by-you")}</p>
                ) : u.actor_id === me?.actor_id ? (
                  <p className="lp-note">{t("user-is-you")}</p>
                ) : (
                  <p>
                    <button
                      type="button"
                      className="lp-button lp-button--primary"
                      aria-label={t("user-confirm-admin-for", { username: u.username })}
                      onClick={() => void update(u, { admin: true })}
                    >
                      {t("user-confirm-admin")}
                    </button>
                  </p>
                )}
              </li>
            ))}
          </ul>
        </section>
      )}

      {provider !== null && <SsoRequests provider={provider} onCreated={load} />}

      <section className="lp-card" aria-labelledby={`${id}-title`}>
        <h3 id={`${id}-title`}>{t("user-create-heading")}</h3>
        {formError !== null && (
          <Banner kind="danger" title={formError} live id={`${id}-form-error`} />
        )}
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
              aria-invalid={invalid.has("username") || undefined}
              aria-errormessage={invalid.has("username") ? `${id}-form-error` : undefined}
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
              aria-invalid={invalid.has("display") || undefined}
              aria-errormessage={invalid.has("display") ? `${id}-form-error` : undefined}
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
              aria-invalid={invalid.has("password") || undefined}
              aria-errormessage={invalid.has("password") ? `${id}-form-error` : undefined}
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
              aria-invalid={invalid.has("confirm") || undefined}
              aria-errormessage={invalid.has("confirm") ? `${id}-form-error` : undefined}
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

      <section className="lp-card" aria-labelledby={`${id}-reset-title`}>
        <h3 id={`${id}-reset-title`}>{t("user-reset-heading")}</h3>
        <p className="lp-prose">{t("user-reset-intro")}</p>
        {provider !== null && <p className="lp-note">{t("users-sso-reset")}</p>}
        {resetError !== null && (
          <Banner kind="danger" title={resetError} live id={`${id}-reset-error`} />
        )}
        <div aria-live="polite">
          {resetDone !== null && <Banner kind="success" title={resetDone} />}
        </div>
        <form className="lp-form" onSubmit={reset} noValidate autoComplete="off">
          <div className="lp-field">
            <label htmlFor={`${id}-reset-user`}>
              {t("user-reset-person")} {t("required")}
            </label>
            <select
              id={`${id}-reset-user`}
              aria-invalid={resetInvalid.has("user") || undefined}
              aria-errormessage={resetInvalid.has("user") ? `${id}-reset-error` : undefined}
              className="lp-input"
              value={resetUser}
              onChange={(e) => setResetUser(e.target.value)}
            >
              <option value="">{t("user-reset-choose")}</option>
              {others.map((u) => (
                <option key={u.actor_id} value={u.username}>
                  {u.display_name} ({u.username})
                </option>
              ))}
            </select>
          </div>
          <div className="lp-field">
            <label htmlFor={`${id}-reset-password`}>
              {t("user-reset-password")} {t("required")}
            </label>
            <input
              id={`${id}-reset-password`}
              aria-invalid={resetInvalid.has("password") || undefined}
              aria-errormessage={resetInvalid.has("password") ? `${id}-reset-error` : undefined}
              name="reset-password"
              type="password"
              className="lp-input"
              value={resetPw}
              onChange={(e) => setResetPw(e.target.value)}
              aria-describedby={`${id}-password-help`}
              autoComplete="new-password"
            />
          </div>
          <div className="lp-field">
            <label htmlFor={`${id}-reset-confirm`}>
              {t("user-reset-confirm")} {t("required")}
            </label>
            <input
              id={`${id}-reset-confirm`}
              aria-invalid={resetInvalid.has("confirm") || undefined}
              aria-errormessage={resetInvalid.has("confirm") ? `${id}-reset-error` : undefined}
              name="reset-confirm"
              type="password"
              className="lp-input"
              value={resetConfirm}
              onChange={(e) => setResetConfirm(e.target.value)}
              autoComplete="new-password"
            />
          </div>
          <p>
            <button type="submit" className="lp-button">
              {t("user-reset-submit")}
            </button>
          </p>
        </form>
      </section>
      {/* Q-34-4: product-defect entries leave the site only as a file an admin sends by hand. */}
      <section className="lp-card" aria-labelledby={`${id}-audit-title`}>
        <h3 id={`${id}-audit-title`}>{t("audit-export-heading")}</h3>
        <p className="lp-prose">{t("audit-export-intro")}</p>
        <ul className="lp-list">
          <li>
            <a href={downloads.auditExport("product-defect")} download>
              {t("audit-export-product-defects")}
            </a>
          </li>
          <li>
            <a href={downloads.auditExport()} download>
              {t("audit-export-all")}
            </a>
          </li>
        </ul>
        <p className="lp-note">{t("audit-export-note")}</p>
      </section>
    </main>
  );
}
