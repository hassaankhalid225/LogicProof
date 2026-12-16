import { type FormEvent, useCallback, useEffect, useId, useState } from "react";
import { ApiError, api } from "../api/client";
import type { ProjectDetail } from "../api/types";
import { StatusBadge, VerdictCountsView } from "../components/Badges";
import { Banner } from "../components/Banner";
import { useErrorText, useT } from "../i18n/useT";
import { href, navigate } from "../router";

type Field = "title" | "old_path" | "new_path" | "register_path" | "hints_path";
const FIELDS: readonly Field[] = ["title", "old_path", "new_path", "register_path", "hints_path"];

/** A project: its change analyses and, for authors, the form to run a new one. */
export function ProjectPage({ pid }: { pid: string }) {
  const t = useT();
  const errorText = useErrorText();
  const [project, setProject] = useState<ProjectDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState<Record<Field, string>>({
    title: "",
    old_path: "",
    new_path: "",
    register_path: "",
    hints_path: "",
  });
  const [busy, setBusy] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const baseId = useId();

  const load = useCallback(() => {
    api
      .project(pid)
      .then((p) => {
        setProject(p);
        document.title = `${p.name} · LogicProof`;
      })
      .catch((e: unknown) =>
        setError(errorText(e instanceof ApiError ? e.code : "server.internal")),
      );
  }, [pid, errorText]);

  useEffect(load, [load]);

  async function run(e: FormEvent) {
    e.preventDefault();
    const missing = FIELDS.filter((f) => f !== "hints_path" && form[f].trim() === "");
    if (missing.length > 0) {
      setFormError(errorText("input.missing"));
      return;
    }
    setBusy(true);
    setFormError(null);
    try {
      const d = await api.createAnalysis(pid, {
        title: form.title,
        old_path: form.old_path.trim(),
        new_path: form.new_path.trim(),
        register_path: form.register_path.trim(),
        hints_path: form.hints_path.trim() === "" ? null : form.hints_path.trim(),
      });
      navigate({ name: "analysis", pid, aid: d.summary.id });
    } catch (err) {
      setFormError(errorText(err instanceof ApiError ? err.code : "server.internal"));
    } finally {
      setBusy(false);
    }
  }

  if (error !== null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1}>
        <h2>{t("project-heading-fallback")}</h2>
        <Banner kind="danger" title={error} live />
      </main>
    );
  }
  if (project === null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1} aria-busy="true">
        <h2>{t("loading")}</h2>
      </main>
    );
  }
  return (
    <main className="lp-main" id="main" tabIndex={-1}>
      <nav aria-label={t("breadcrumb-label")} className="lp-breadcrumb">
        <ol>
          <li>
            <a href={href({ name: "projects" })}>{t("projects-heading")}</a>
          </li>
          <li aria-current="page">{project.name}</li>
        </ol>
      </nav>
      <h2>{project.name}</h2>
      <p className="lp-muted">
        {t("project-my-roles", {
          roles:
            project.my_roles.length === 0
              ? t("roles-none")
              : project.my_roles.map((r) => t(`role-${r}`)).join(", "),
        })}
      </p>

      <section className="lp-card" aria-labelledby="analyses-title">
        <h3 id="analyses-title">{t("analyses-heading")}</h3>
        {project.analyses.length === 0 ? (
          <p className="lp-prose">{t("analyses-empty")}</p>
        ) : (
          <div className="lp-table-wrap">
            <table className="lp-table">
              <caption className="lp-visually-hidden">{t("analyses-heading")}</caption>
              <thead>
                <tr>
                  <th scope="col">{t("col-analysis")}</th>
                  <th scope="col">{t("col-status")}</th>
                  <th scope="col">{t("col-verdicts")}</th>
                  <th scope="col">{t("col-author")}</th>
                  <th scope="col">{t("col-created")}</th>
                </tr>
              </thead>
              <tbody>
                {project.analyses.map((a) => (
                  <tr key={a.id}>
                    <th scope="row">
                      <a href={href({ name: "analysis", pid, aid: a.id })}>
                        <span className="lp-code">{a.id}</span> {a.title}
                      </a>
                    </th>
                    <td>
                      <StatusBadge status={a.status} />
                    </td>
                    <td>
                      <VerdictCountsView counts={a.counts} />
                    </td>
                    <td>{a.author.display_name}</td>
                    <td>
                      <time dateTime={a.created_at}>{a.created_at}</time>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {project.can_create_analysis && (
        <section className="lp-card" aria-labelledby="new-title">
          <h3 id="new-title">{t("new-analysis-heading")}</h3>
          <p className="lp-prose">{t("new-analysis-intro", { root: project.input_root_label })}</p>
          {formError !== null && <Banner kind="danger" title={formError} live />}
          <form className="lp-form" onSubmit={run} noValidate>
            {FIELDS.map((f) => (
              <div className="lp-field" key={f}>
                <label htmlFor={`${baseId}-${f}`}>
                  {t(`new-analysis-${f.replace("_", "-")}`)}
                  {f === "hints_path" ? ` ${t("optional")}` : ` ${t("required")}`}
                </label>
                <input
                  id={`${baseId}-${f}`}
                  name={f}
                  className={f === "title" ? "lp-input" : "lp-input lp-code"}
                  value={form[f]}
                  onChange={(e) => setForm({ ...form, [f]: e.target.value })}
                  aria-describedby={f === "title" ? undefined : `${baseId}-paths-help`}
                  spellCheck={false}
                  autoComplete="off"
                />
              </div>
            ))}
            <p id={`${baseId}-paths-help`} className="lp-note">
              {t("new-analysis-paths-help", { root: project.input_root_label })}
            </p>
            <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
              {busy ? t("new-analysis-busy") : t("new-analysis-submit")}
            </button>
            <p className="lp-visually-hidden" aria-live="polite">
              {busy ? t("new-analysis-busy") : ""}
            </p>
          </form>
        </section>
      )}
    </main>
  );
}
