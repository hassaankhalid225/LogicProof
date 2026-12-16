import { type FormEvent, useCallback, useEffect, useId, useState } from "react";
import { ApiError, api } from "../api/client";
import type { ProjectSummary, UserInfo } from "../api/types";
import { Banner } from "../components/Banner";
import { DataTable } from "../components/DataTable";
import { LoadError, PageHeader, Skeleton } from "../components/PageHeader";
import { useToast } from "../components/Toasts";
import { useErrorText, useT } from "../i18n/useT";
import { href } from "../router";

/** Project list. Admins create projects here and assign roles on the project page. */
export function ProjectsPage({ user }: { user: UserInfo }) {
  const t = useT();
  const errorText = useErrorText();
  const toast = useToast();
  const [projects, setProjects] = useState<ProjectSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [formError, setFormError] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [folder, setFolder] = useState("");
  const nameId = useId();
  const folderId = useId();

  const load = useCallback(() => {
    setError(null);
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
    setFormError(null);
    try {
      const p = await api.createProject(name, folder);
      setName("");
      setFolder("");
      toast({ kind: "success", text: t("project-created", { name: p.name, id: p.id }) });
      load();
    } catch (err) {
      setFormError(errorText(err instanceof ApiError ? err.code : "server.internal"));
    }
  }

  return (
    <main className="lp-main" id="main" tabIndex={-1}>
      <PageHeader title={t("projects-heading")} intro={t("projects-intro")} />
      {error !== null && <LoadError message={error} retry={load} />}
      {projects === null && error === null && <Skeleton />}
      {projects !== null && (
        <section className="lp-card">
          <DataTable
            caption={t("projects-caption")}
            rows={projects}
            rowKey={(p) => p.id}
            filterLabel={t("projects-filter")}
            empty={
              <p className="lp-prose">
                {user.admin ? t("projects-empty-admin") : t("projects-empty")}
              </p>
            }
            columns={[
              {
                key: "project",
                header: t("col-project"),
                rowHeader: true,
                sort: (p) => p.name,
                text: (p) => `${p.name} ${p.id}`,
                cell: (p) => (
                  <>
                    <a href={href({ name: "project", pid: p.id })}>{p.name}</a>{" "}
                    <span className="lp-muted lp-code">{p.id}</span>
                  </>
                ),
              },
              {
                key: "roles",
                header: t("col-my-roles"),
                text: (p) => p.my_roles.map((r) => t(`role-${r}`)).join(" "),
                cell: (p) =>
                  p.my_roles.length === 0
                    ? t("roles-none")
                    : p.my_roles.map((r) => t(`role-${r}`)).join(", "),
              },
              {
                key: "analyses",
                header: t("col-analyses"),
                numeric: true,
                sort: (p) => p.analyses,
                cell: (p) => p.analyses,
              },
              {
                key: "in-review",
                header: t("col-in-review"),
                numeric: true,
                sort: (p) => p.in_review,
                cell: (p) => p.in_review,
              },
            ]}
          />
        </section>
      )}
      {user.admin && (
        <section className="lp-card" aria-labelledby="project-create-title">
          <h3 id="project-create-title">{t("project-create-heading")}</h3>
          {formError !== null && <Banner kind="danger" title={formError} live />}
          <form className="lp-form lp-form--inline" onSubmit={create}>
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
          </form>
          <p className="lp-note">{t("project-roles-note")}</p>
        </section>
      )}
    </main>
  );
}
