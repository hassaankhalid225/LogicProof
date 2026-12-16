import { type FormEvent, useCallback, useEffect, useId, useState } from "react";
import { ApiError, api } from "../api/client";
import type { SsoRequestInfo } from "../api/types";
import { useErrorText, useT } from "../i18n/useT";
import { Banner } from "./Banner";
import { TableWrap } from "./TableWrap";
import { Time } from "./Time";

type Notice = { kind: "success" | "danger"; text: string } | null;

/** A user-name suggestion from the provider's hint (the server checks the rules again). */
function suggest(r: SsoRequestInfo): string {
  const base = (r.username_hint ?? "").split("@")[0] ?? "";
  return base.replace(/[^A-Za-z0-9._-]/g, "").slice(0, 64);
}

/**
 * Single sign-on requests (administrators, ADR-0041): identities that signed in at the provider
 * without a linked account. The administrator creates an account for one (no roles, no
 * password; it is linked to that issuer and subject) or dismisses it. Names and e-mail
 * addresses from the provider are hints only, never the identity.
 */
export function SsoRequests({ provider, onCreated }: { provider: string; onCreated: () => void }) {
  const t = useT();
  const errorText = useErrorText();
  const id = useId();
  const [requests, setRequests] = useState<SsoRequestInfo[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [notice, setNotice] = useState<Notice>(null);
  const [names, setNames] = useState<Record<string, { username: string; display: string }>>({});

  const load = useCallback(() => {
    api
      .ssoRequests()
      .then((rs) => {
        setRequests(rs);
        setNames((prev) => {
          const next = { ...prev };
          for (const r of rs) {
            next[r.id] ??= { username: suggest(r), display: r.name_hint ?? "" };
          }
          return next;
        });
      })
      .catch((e: unknown) =>
        setLoadError(errorText(e instanceof ApiError ? e.code : "server.internal")),
      );
  }, [errorText]);

  useEffect(load, [load]);

  const fail = (err: unknown) =>
    setNotice({
      kind: "danger",
      text: errorText(err instanceof ApiError ? err.code : "server.internal"),
    });

  async function create(e: FormEvent, r: SsoRequestInfo) {
    e.preventDefault();
    setNotice(null);
    const n = names[r.id] ?? { username: "", display: "" };
    try {
      const u = await api.createSsoAccount(r.id, {
        username: n.username.trim(),
        display_name: n.display.trim(),
      });
      setNotice({ kind: "success", text: t("users-sso-created", { username: u.username }) });
      load();
      onCreated();
    } catch (err) {
      fail(err);
    }
  }

  async function dismiss(r: SsoRequestInfo) {
    setNotice(null);
    try {
      await api.dismissSsoRequest(r.id);
      setNotice({ kind: "success", text: t("users-sso-dismissed") });
      load();
    } catch (err) {
      fail(err);
    }
  }

  return (
    <section className="lp-card" aria-labelledby={`${id}-title`}>
      <h3 id={`${id}-title`}>{t("users-sso-requests-heading")}</h3>
      <p className="lp-prose">{t("users-sso-requests-intro", { provider })}</p>
      {loadError !== null && <Banner kind="danger" title={loadError} live />}
      <div aria-live="polite">
        {notice !== null && <Banner kind={notice.kind} title={notice.text} />}
      </div>
      {requests !== null && requests.length === 0 && (
        <p className="lp-note">{t("users-sso-requests-none")}</p>
      )}
      {requests !== null && requests.length > 0 && (
        <TableWrap label={t("users-sso-requests-heading")}>
          <table className="lp-table">
            <caption className="lp-visually-hidden">{t("users-sso-requests-heading")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("col-sso-subject")}</th>
                <th scope="col">{t("col-sso-hints")}</th>
                <th scope="col">{t("col-sso-last")}</th>
                <th scope="col">{t("col-sso-attempts")}</th>
                <th scope="col">{t("col-account-actions")}</th>
              </tr>
            </thead>
            <tbody>
              {requests.map((r) => {
                const n = names[r.id] ?? { username: "", display: "" };
                const set = (patch: Partial<typeof n>) =>
                  setNames((prev) => ({ ...prev, [r.id]: { ...n, ...patch } }));
                return (
                  <tr key={r.id}>
                    <th scope="row">
                      <span className="lp-code">{r.issuer}</span>
                      <br />
                      <span className="lp-code">{r.subject}</span>
                    </th>
                    <td>
                      {[r.name_hint, r.username_hint, r.email_hint]
                        .filter((x): x is string => typeof x === "string" && x !== "")
                        .join(" · ")}
                    </td>
                    <td>
                      <Time value={r.last_at} />
                    </td>
                    <td>{r.attempts}</td>
                    <td>
                      <form
                        className="lp-form lp-form--inline"
                        onSubmit={(e) => void create(e, r)}
                        noValidate
                        autoComplete="off"
                      >
                        <div className="lp-field">
                          <label htmlFor={`${id}-${r.id}-u`}>
                            {t("users-sso-username")} {t("required")}
                          </label>
                          <input
                            id={`${id}-${r.id}-u`}
                            className="lp-input lp-code"
                            value={n.username}
                            onChange={(e) => set({ username: e.target.value })}
                            maxLength={64}
                            spellCheck={false}
                            autoCapitalize="none"
                          />
                        </div>
                        <div className="lp-field">
                          <label htmlFor={`${id}-${r.id}-d`}>
                            {t("users-sso-display-name")} {t("required")}
                          </label>
                          <input
                            id={`${id}-${r.id}-d`}
                            className="lp-input"
                            value={n.display}
                            onChange={(e) => set({ display: e.target.value })}
                            maxLength={120}
                          />
                        </div>
                        <p className="lp-button-row">
                          <button type="submit" className="lp-button lp-button--primary">
                            {t("users-sso-create")}
                          </button>
                          <button
                            type="button"
                            className="lp-button"
                            onClick={() => void dismiss(r)}
                          >
                            {t("users-sso-dismiss")}
                          </button>
                        </p>
                      </form>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </TableWrap>
      )}
    </section>
  );
}
