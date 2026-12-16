import { type FormEvent, useCallback, useEffect, useId, useState } from "react";
import { ApiError, api } from "../api/client";
import type { ProjectSummary, UserInfo } from "../api/types";
import { Banner } from "../components/Banner";
import { TableWrap } from "../components/TableWrap";
import { useErrorText, useT } from "../i18n/useT";
import { href } from "../router";

/** Project list. Admins create projects here and assign roles on the project page. */
export function ProjectsPage({ user }: { user: UserInfo }) {
  const t = useT();
  const errorText = useErrorText();
  const [projects, setProjects] = useState<ProjectSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [folder, setFolder] = useState("");
  const nameId = useId();
  const folderId = useId();

  const load = useCallback(() => {
    api
      .projects()
      .then(setProjects)
      .catch((e: unknown) =>
        setError(errorText(e instanceof ApiError ? e.code : "server.internal")),
      );
  }, [errorText]);

  useEffect(load, [load]);

  async function create(e: FormEvent) {
    e.preventDefault();
    try {
      await api.createProject(name, folder);
      setName("");
      setFolder("");
      load();
    } catch (err) {
      setError(errorText(err instanceof ApiError ? err.code : "server.internal"));
    }
  }

  return (
    <main className="lp-main" id="main" tabIndex={-1}>
      <h2>{t("projects-heading")}</h2>
      {error !== null && <Banner kind="danger" title={error} live />}
      {projects === null && error === null && (
        <p className="lp-note" aria-busy="true">
          {t("loading")}
        </p>
      )}
      {projects !== null && projects.length === 0 && (
        <section className="lp-card">
          <p className="lp-prose">{user.admin ? t("projects-empty-admin") : t("projects-empty")}</p>
        </section>
      )}
      {projects !== null && projects.length > 0 && (
        <TableWrap label={t("projects-caption")}>
          <table className="lp-table">
            <caption>{t("projects-caption")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("col-project")}</th>
                <th scope="col">{t("col-my-roles")}</th>
                <th scope="col" className="lp-num">
                  {t("col-analyses")}
                </th>
                <th scope="col" className="lp-num">
                  {t("col-in-review")}
                </th>
              </tr>
            </thead>
            <tbody>
              {projects.map((p) => (
                <tr key={p.id}>
                  <th scope="row">
                    <a href={href({ name: "project", pid: p.id })}>{p.name}</a>{" "}
                    <span className="lp-muted lp-code">{p.id}</span>
                  </th>
                  <td>
                    {p.my_roles.length === 0
                      ? t("roles-none")
                      : p.my_roles.map((r) => t(`role-${r}`)).join(", ")}
                  </td>
                  <td className="lp-num">{p.analyses}</td>
                  <td className="lp-num">{p.in_review}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </TableWrap>
      )}
      {user.admin && (
        <form className="lp-card lp-form lp-form--inline" onSubmit={create}>
          <h3>{t("project-create-heading")}</h3>
          <div className="lp-field">
            <label htmlFor={nameId}>{t("project-create-name")}</label>
            <input
              id={nameId}
              className="lp-input"
              value={name}
              onChange={(e) => setName(e.target.value)}
              required
            />
          </div>
          <div className="lp-field">
            <label htmlFor={folderId}>{t("project-create-folder")}</label>
            <input
              id={folderId}
              className="lp-input lp-code"
              value={folder}
              onChange={(e) => setFolder(e.target.value)}
              aria-describedby={`${folderId}-help`}
              spellCheck={false}
              autoCapitalize="none"
            />
            <p id={`${folderId}-help`} className="lp-note">
              {t("project-create-folder-help")}
            </p>
          </div>
          <button type="submit" className="lp-button lp-button--primary">
            {t("project-create-submit")}
          </button>
          <p className="lp-note">{t("project-roles-note")}</p>
        </form>
      )}
    </main>
  );
}
