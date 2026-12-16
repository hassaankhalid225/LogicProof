import { useEffect, useState } from "react";
import { ApiError, api } from "../api/client";
import type { Dashboard, ProjectDashboard, StatusCounts, UserInfo } from "../api/types";
import { StatusBadge, VerdictBadge, VerdictCountsView } from "../components/Badges";
import { Banner } from "../components/Banner";
import { TableWrap } from "../components/TableWrap";
import { useErrorText, useT } from "../i18n/useT";
import { href } from "../router";

const COUNTS: readonly { key: keyof StatusCounts; status: string }[] = [
  { key: "draft", status: "draft" },
  { key: "in_review", status: "in-review" },
  { key: "needs_analysis", status: "needs-analysis" },
  { key: "approved", status: "approved" },
  { key: "rejected", status: "rejected" },
];

/**
 * Home page: per project, analyses by status (stat tiles), reviews waiting for the
 * signed-in person's decision and the latest affected/unknown verdicts. Plain lists and
 * tables only (no chart library); every number has a text label.
 */
export function DashboardPage({ user }: { user: UserInfo }) {
  const t = useT();
  const errorText = useErrorText();
  const [data, setData] = useState<Dashboard | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .dashboard()
      .then(setData)
      .catch((e: unknown) =>
        setError(errorText(e instanceof ApiError ? e.code : "server.internal")),
      );
  }, [errorText]);

  return (
    <main className="lp-main" id="main" tabIndex={-1}>
      <h2>{t("dashboard-heading")}</h2>
      <p className="lp-prose">{t("dashboard-intro")}</p>
      {error !== null && <Banner kind="danger" title={error} live />}
      {data === null && error === null && (
        <p className="lp-note" aria-busy="true">
          {t("loading")}
        </p>
      )}
      {data !== null && data.projects.length === 0 && (
        <section className="lp-card">
          <p className="lp-prose">
            {user.admin ? t("dashboard-empty-admin") : t("dashboard-empty")}{" "}
            <a href={href({ name: "projects" })}>{t("nav-projects")}</a>
          </p>
        </section>
      )}
      {data?.projects.map((p) => (
        <ProjectTile key={p.id} project={p} />
      ))}
    </main>
  );
}

function ProjectTile({ project: p }: { project: ProjectDashboard }) {
  const t = useT();
  const titleId = `dash-${p.id}`;
  return (
    <section className="lp-card" aria-labelledby={titleId}>
      <h3 id={titleId}>
        <a href={href({ name: "project", pid: p.id })}>{p.name}</a>{" "}
        <span className="lp-muted lp-code">{p.id}</span>
      </h3>
      <p className="lp-muted">
        {t("project-my-roles", {
          roles:
            p.my_roles.length === 0
              ? t("roles-none")
              : p.my_roles.map((r) => t(`role-${r}`)).join(", "),
        })}
      </p>
      <h4 id={`${titleId}-counts`}>{t("dashboard-counts")}</h4>
      <dl className="lp-stats" aria-labelledby={`${titleId}-counts`}>
        {COUNTS.map((c) => (
          <div key={c.key}>
            <dt>{t(`status-${c.status}`)}</dt>
            <dd>{p.status_counts[c.key]}</dd>
          </div>
        ))}
      </dl>
      {!p.can_read && <p className="lp-note">{t("dashboard-admin-note")}</p>}
      {p.can_read && (
        <>
          <div className="lp-subsection">
            <h4 id={`${titleId}-waiting`}>{t("dashboard-waiting")}</h4>
            {p.waiting_for_me.length === 0 ? (
              <p className="lp-prose">{t("dashboard-waiting-none")}</p>
            ) : (
              <TableWrap label={t("dashboard-waiting")}>
                <table className="lp-table" aria-labelledby={`${titleId}-waiting`}>
                  <thead>
                    <tr>
                      <th scope="col">{t("col-analysis")}</th>
                      <th scope="col">{t("col-status")}</th>
                      <th scope="col">{t("col-verdicts")}</th>
                      <th scope="col">{t("col-author")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {p.waiting_for_me.map((a) => (
                      <tr key={a.id}>
                        <th scope="row">
                          <a href={href({ name: "analysis", pid: p.id, aid: a.id })}>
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
                      </tr>
                    ))}
                  </tbody>
                </table>
              </TableWrap>
            )}
          </div>
          <div className="lp-subsection">
            <h4 id={`${titleId}-flags`}>{t("dashboard-flags")}</h4>
            <p className="lp-note">{t("dashboard-flags-intro")}</p>
            {p.recent_flags.length === 0 ? (
              <p className="lp-prose">{t("dashboard-flags-none")}</p>
            ) : (
              <TableWrap label={t("dashboard-flags")}>
                <table className="lp-table" aria-labelledby={`${titleId}-flags`}>
                  <thead>
                    <tr>
                      <th scope="col">{t("col-function")}</th>
                      <th scope="col">{t("col-verdict")}</th>
                      <th scope="col">{t("col-analysis")}</th>
                      <th scope="col">{t("col-status")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {p.recent_flags.map((f) => (
                      <tr key={`${f.analysis.id}/${f.function_id}`}>
                        <th scope="row">
                          <span className="lp-code">{f.function_id}</span> {f.function_name}
                        </th>
                        <td>
                          <VerdictBadge verdict={f.verdict} size="sm" />
                        </td>
                        <td>
                          <a href={href({ name: "analysis", pid: p.id, aid: f.analysis.id })}>
                            <span className="lp-code">{f.analysis.id}</span> {f.analysis.title}
                          </a>
                        </td>
                        <td>
                          <StatusBadge status={f.analysis.status} />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </TableWrap>
            )}
          </div>
        </>
      )}
    </section>
  );
}
