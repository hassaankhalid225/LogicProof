import { type FormEvent, useCallback, useEffect, useId, useRef, useState } from "react";
import { ApiError, api } from "../api/client";
import type { AnalysisJob, JobState, ProjectDetail, Role, UserInfo } from "../api/types";
import { StatusBadge, VerdictCountsView } from "../components/Badges";
import { Banner } from "../components/Banner";
import { TableWrap } from "../components/TableWrap";
import { useErrorText, useT } from "../i18n/useT";
import { href, navigate } from "../router";

type Field =
  "title" | "old_path" | "new_path" | "register_path" | "hints_path" | "vendor_compare_path";
const FIELDS: readonly Field[] = ["title", "old_path", "new_path", "register_path", "hints_path"];
const VENDOR_FIELDS: readonly Field[] = ["vendor_compare_path"];
const OPTIONAL: ReadonlySet<Field> = new Set(["hints_path", ...VENDOR_FIELDS]);

/** How often a running analysis job is asked for its state. */
export const JOB_POLL_MS = 500;

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/** Polls a job until it is done or failed; `onState` sees every state on the way. */
async function waitForJob(
  pid: string,
  job: AnalysisJob,
  onState: (s: JobState) => void,
  alive: () => boolean,
): Promise<AnalysisJob> {
  let j = job;
  while (j.state === "queued" || j.state === "running") {
    onState(j.state);
    await sleep(JOB_POLL_MS);
    if (!alive()) return j;
    j = await api.job(pid, j.id);
  }
  return j;
}

export const ROLES: readonly Role[] = [
  "viewer",
  "author",
  "safety-reviewer",
  "safety-approver",
  "release-manager",
  "auditor",
];

/** A project: members, change analyses and, for authors, the form to run a new one. */
export function ProjectPage({ pid, user }: { pid: string; user: UserInfo }) {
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
    vendor_compare_path: "",
  });
  const [busy, setBusy] = useState(false);
  const [jobState, setJobState] = useState<JobState | null>(null);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  const [formError, setFormError] = useState<string | null>(null);
  const [invalid, setInvalid] = useState<ReadonlySet<Field>>(new Set());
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
    // One job at a time from this form (the button stays focusable while busy).
    if (busy) return;
    const missing = FIELDS.filter((f) => !OPTIONAL.has(f) && form[f].trim() === "");
    setInvalid(new Set(missing));
    if (missing.length > 0) {
      // Name the empty fields (3.3.1), not only "fill in all required fields".
      const names = missing.map((f) => t(`new-analysis-${f.replaceAll("_", "-")}`)).join(", ");
      setFormError(t("error-fields-missing", { fields: names }));
      return;
    }
    const opt = (f: Field) => (form[f].trim() === "" ? null : form[f].trim());
    setBusy(true);
    setFormError(null);
    try {
      const started = await api.createAnalysis(pid, {
        title: form.title,
        old_path: form.old_path.trim(),
        new_path: form.new_path.trim(),
        register_path: form.register_path.trim(),
        hints_path: opt("hints_path"),
        vendor_compare_path: opt("vendor_compare_path"),
      });
      const j = await waitForJob(pid, started, setJobState, () => alive.current);
      if (!alive.current) return;
      if (j.state === "done" && j.analysis_id !== null) {
        navigate({ name: "analysis", pid, aid: j.analysis_id });
        return;
      }
      setFormError(errorText(j.error?.code ?? "analysis.internal"));
    } catch (err) {
      if (alive.current) {
        setFormError(errorText(err instanceof ApiError ? err.code : "server.internal"));
      }
    } finally {
      if (alive.current) {
        setBusy(false);
        setJobState(null);
      }
    }
  }

  function field(f: Field) {
    const path = f !== "title";
    const help = [
      ...(path ? [`${baseId}-paths-help`] : []),
      ...(VENDOR_FIELDS.includes(f) ? [`${baseId}-vendor-help`] : []),
    ];
    return (
      <div className="lp-field" key={f}>
        <label htmlFor={`${baseId}-${f}`}>
          {t(`new-analysis-${f.replaceAll("_", "-")}`)}
          {OPTIONAL.has(f) ? ` ${t("optional")}` : ` ${t("required")}`}
        </label>
        <input
          id={`${baseId}-${f}`}
          name={f}
          className={path ? "lp-input lp-code" : "lp-input"}
          value={form[f]}
          onChange={(e) => setForm({ ...form, [f]: e.target.value })}
          aria-describedby={help.length === 0 ? undefined : help.join(" ")}
          aria-invalid={invalid.has(f) || undefined}
          aria-errormessage={invalid.has(f) ? `${baseId}-form-error` : undefined}
          spellCheck={false}
          autoComplete="off"
        />
      </div>
    );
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

      <p>
        <a href={href({ name: "releases", pid })}>{t("releases-link")}</a>
      </p>

      <Members project={project} admin={user.admin} onChange={load} />

      <section className="lp-card" aria-labelledby="analyses-title">
        <h3 id="analyses-title">{t("analyses-heading")}</h3>
        {project.analyses.length === 0 ? (
          <p className="lp-prose">{t("analyses-empty")}</p>
        ) : (
          <TableWrap label={t("analyses-heading")}>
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
          </TableWrap>
        )}
      </section>

      {project.can_create_analysis && (
        <section className="lp-card" aria-labelledby="new-title">
          <h3 id="new-title">{t("new-analysis-heading")}</h3>
          <p className="lp-prose">{t("new-analysis-intro", { root: project.input_root_label })}</p>
          {formError !== null && (
            <Banner kind="danger" title={formError} live id={`${baseId}-form-error`} />
          )}
          <form className="lp-form" onSubmit={run} noValidate>
            {FIELDS.map((f) => field(f))}
            <p id={`${baseId}-paths-help`} className="lp-note">
              {t("new-analysis-paths-help", { root: project.input_root_label })}
            </p>
            <fieldset className="lp-fieldset">
              <legend>{t("new-analysis-vendor-heading")}</legend>
              <p className="lp-note" id={`${baseId}-vendor-help`}>
                {t("new-analysis-vendor-intro")}
              </p>
              {VENDOR_FIELDS.map((f) => field(f))}
            </fieldset>
            <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
              {busy ? t("new-analysis-busy") : t("new-analysis-submit")}
            </button>
            {/* Polite live region present from the start: announces queued / running. */}
            <p className="lp-note" aria-live="polite" data-testid="job-state">
              {busy && jobState !== null ? t(`job-state-${jobState}`) : ""}
            </p>
          </form>
        </section>
      )}
    </main>
  );
}

/** Members table; for administrators also the form to set a person's roles. */
function Members({
  project,
  admin,
  onChange,
}: {
  project: ProjectDetail;
  admin: boolean;
  onChange: () => void;
}) {
  const t = useT();
  const errorText = useErrorText();
  const id = useId();
  const [users, setUsers] = useState<UserInfo[] | null>(null);
  const [username, setUsername] = useState("");
  const [roles, setRoles] = useState<Role[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);

  useEffect(() => {
    if (!admin) return;
    api
      .users()
      .then((us) => setUsers(us.filter((u) => !u.admin)))
      .catch((e: unknown) =>
        setError(errorText(e instanceof ApiError ? e.code : "server.internal")),
      );
  }, [admin, errorText]);

  function choose(name: string) {
    setUsername(name);
    setSaved(null);
    setRoles(project.members.find((m) => m.username === name)?.roles ?? []);
  }

  async function save(e: FormEvent) {
    e.preventDefault();
    if (username === "") {
      setError(t("error-fields-missing", { fields: t("members-person") }));
      return;
    }
    setBusy(true);
    setError(null);
    setSaved(null);
    try {
      await api.setMemberRoles(project.id, username, roles);
      const who = users?.find((u) => u.username === username)?.display_name ?? username;
      setSaved(t("members-saved", { name: who }));
      onChange();
    } catch (err) {
      setError(errorText(err instanceof ApiError ? err.code : "server.internal"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="lp-card" aria-labelledby={`${id}-members`}>
      <h3 id={`${id}-members`}>{t("members-heading")}</h3>
      {project.members.length === 0 ? (
        <p className="lp-prose">{t("members-none")}</p>
      ) : (
        <TableWrap label={t("members-heading")}>
          <table className="lp-table" aria-labelledby={`${id}-members`}>
            <thead>
              <tr>
                <th scope="col">{t("col-member")}</th>
                <th scope="col">{t("col-username")}</th>
                <th scope="col">{t("col-roles")}</th>
              </tr>
            </thead>
            <tbody>
              {project.members.map((m) => (
                <tr key={m.person.actor_id}>
                  <th scope="row">{m.person.display_name}</th>
                  <td>
                    <span className="lp-code">{m.username}</span>
                  </td>
                  <td>{m.roles.map((r) => t(`role-${r}`)).join(", ")}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </TableWrap>
      )}
      {admin && (
        <div className="lp-subsection">
          <h4 id={`${id}-edit`}>{t("members-edit-heading")}</h4>
          <p className="lp-note">{t("members-edit-intro")}</p>
          {error !== null && <Banner kind="danger" title={error} live />}
          {/* Polite live region present from the start, so the success message is announced. */}
          <div aria-live="polite">{saved !== null && <Banner kind="success" title={saved} />}</div>
          {users !== null && users.length === 0 ? (
            <p className="lp-prose">{t("members-no-users")}</p>
          ) : (
            <form className="lp-form" onSubmit={save} aria-labelledby={`${id}-edit`} noValidate>
              <div className="lp-field">
                <label htmlFor={`${id}-person`}>{t("members-person")}</label>
                <select
                  id={`${id}-person`}
                  className="lp-input"
                  aria-invalid={(error !== null && username === "") || undefined}
                  value={username}
                  onChange={(e) => choose(e.target.value)}
                >
                  <option value="">{t("members-choose")}</option>
                  {(users ?? []).map((u) => (
                    <option key={u.actor_id} value={u.username}>
                      {u.display_name} ({u.username})
                    </option>
                  ))}
                </select>
              </div>
              <fieldset className="lp-fieldset">
                <legend>{t("members-roles")}</legend>
                {ROLES.map((r) => (
                  <div className="lp-check" key={r}>
                    <input
                      id={`${id}-role-${r}`}
                      type="checkbox"
                      checked={roles.includes(r)}
                      disabled={username === ""}
                      onChange={(e) =>
                        setRoles(e.target.checked ? [...roles, r] : roles.filter((x) => x !== r))
                      }
                    />
                    <label htmlFor={`${id}-role-${r}`}>{t(`role-${r}`)}</label>
                  </div>
                ))}
              </fieldset>
              <p>
                <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
                  {t("members-save")}
                </button>
              </p>
            </form>
          )}
        </div>
      )}
    </section>
  );
}
