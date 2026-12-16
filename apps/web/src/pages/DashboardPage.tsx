import { useCallback, useEffect, useState } from "react";
import { ApiError, api } from "../api/client";
import type {
  AnalysisSummary,
  Dashboard,
  FlaggedVerdict,
  Notification,
  ProjectDashboard,
  StatusCounts,
  UserInfo,
} from "../api/types";
import { StatusBadge, VerdictBadge, VerdictCountsView } from "../components/Badges";
import { DataTable } from "../components/DataTable";
import { LoadError, PageHeader, Skeleton } from "../components/PageHeader";
import { Time } from "../components/Time";
import { useErrorText, useT } from "../i18n/useT";
import { href } from "../router";

const COUNTS: readonly { key: keyof StatusCounts; status: string }[] = [
  { key: "draft", status: "draft" },
  { key: "in_review", status: "in-review" },
  { key: "needs_analysis", status: "needs-analysis" },
  { key: "approved", status: "approved" },
  { key: "rejected", status: "rejected" },
];

type Row = AnalysisSummary & { projectName: string };
type Flag = FlaggedVerdict & { projectId: string; projectName: string };

/** Analyses the person authored that wait for them: drafts and changes sent back. */
const MINE = new Set(["draft", "needs-analysis"]);

/** Moves focus to a section heading without changing the hash (the hash is the route). */
function jump(id: string) {
  const el = document.getElementById(id);
  el?.scrollIntoView?.({ block: "start" });
  el?.focus();
}

/**
 * Home page as a work queue (ADR-0049): what needs the signed-in person first (reviews
 * waiting for their decision, their own drafts and changes sent back, unread mentions), with
 * counts and direct links; then recently flagged safety functions and each project's analyses
 * by status. The server decides what is "waiting for me" (API-13). Plain tables, no charts.
 */
export function DashboardPage({ user }: { user: UserInfo }) {
  const t = useT();
  const errorText = useErrorText();
  const [data, setData] = useState<Dashboard | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [mine, setMine] = useState<Row[]>([]);
  const [mentions, setMentions] = useState<Notification[]>([]);

  const load = useCallback(() => {
    setError(null);
    api
      .dashboard()
      .then((d) => {
        setData(d);
        // Own drafts: from the projects where the person may author (no new server API).
        const authored = d.projects.filter((p) => p.can_read && p.my_roles.includes("author"));
        Promise.all(
          authored.map((p) =>
            api
              .project(p.id)
              .then((detail) =>
                detail.analyses
                  .filter((a) => a.author.actor_id === user.actor_id && MINE.has(a.status))
                  .map((a) => ({ ...a, projectName: p.name })),
              )
              .catch(() => [] as Row[]),
          ),
        ).then((lists) => setMine(lists.flat()));
      })
      .catch((e: unknown) =>
        setError(errorText(e instanceof ApiError ? e.code : "server.internal")),
      );
    api
      .notifications()
      .then((n) => setMentions(n.items.filter((x) => !x.read)))
      .catch(() => setMentions([]));
  }, [errorText, user.actor_id]);

  useEffect(load, [load]);

  const waiting: Row[] = (data?.projects ?? []).flatMap((p) =>
    p.waiting_for_me.map((a) => ({ ...a, projectName: p.name })),
  );
  const flags: Flag[] = (data?.projects ?? []).flatMap((p) =>
    p.recent_flags.map((f) => ({ ...f, projectId: p.id, projectName: p.name })),
  );
  const readable = (data?.projects ?? []).some((p) => p.can_read);

  return (
    <main className="lp-main lp-main--wide" id="main" tabIndex={-1}>
      <PageHeader title={t("dashboard-heading")} intro={t("dashboard-intro")} />
      {error !== null && <LoadError message={error} retry={load} />}
      {data === null && error === null && <Skeleton />}
      {data !== null && data.projects.length === 0 && (
        <section className="lp-card lp-empty-state">
          <p className="lp-prose">
            {user.admin ? t("dashboard-empty-admin") : t("dashboard-empty")}{" "}
          </p>
          <p>
            <a className="lp-button lp-button--primary" href={href({ name: "projects" })}>
              {t("nav-projects")}
            </a>
          </p>
        </section>
      )}
      {data !== null && readable && (
        <section className="lp-card lp-queue-card" aria-labelledby="queue-title">
          <h3 id="queue-title">{t("queue-heading")}</h3>
          <ul className="lp-queue">
            <li>
              <button type="button" className="lp-queue__tile" onClick={() => jump("q-waiting")}>
                <span className="lp-queue__n">{waiting.length}</span>
                <span>{t("queue-reviews", { n: waiting.length })}</span>
              </button>
            </li>
            <li>
              <button type="button" className="lp-queue__tile" onClick={() => jump("q-mine")}>
                <span className="lp-queue__n">{mine.length}</span>
                <span>{t("queue-mine", { n: mine.length })}</span>
              </button>
            </li>
            <li>
              <button type="button" className="lp-queue__tile" onClick={() => jump("q-mentions")}>
                <span className="lp-queue__n">{mentions.length}</span>
                <span>{t("queue-mentions", { n: mentions.length })}</span>
              </button>
            </li>
          </ul>

          <h4 id="q-waiting" tabIndex={-1}>
            {t("dashboard-waiting")}
          </h4>
          <DataTable
            caption={t("dashboard-waiting")}
            captionHidden
            rows={waiting}
            rowKey={(a) => `${a.project_id}/${a.id}`}
            empty={<p className="lp-prose">{t("dashboard-waiting-none")}</p>}
            columns={[
              {
                key: "analysis",
                header: t("col-analysis"),
                rowHeader: true,
                sort: (a) => a.id,
                text: (a) => `${a.id} ${a.title}`,
                cell: (a) => (
                  <a href={href({ name: "analysis", pid: a.project_id, aid: a.id })}>
                    <span className="lp-code">{a.id}</span> {a.title}
                  </a>
                ),
              },
              {
                key: "project",
                header: t("col-project"),
                sort: (a) => a.projectName,
                cell: (a) => a.projectName,
              },
              {
                key: "status",
                header: t("col-status"),
                cell: (a) => <StatusBadge status={a.status} />,
              },
              {
                key: "verdicts",
                header: t("col-verdicts"),
                cell: (a) => <VerdictCountsView counts={a.counts} />,
              },
              {
                key: "author",
                header: t("col-author"),
                sort: (a) => a.author.display_name,
                cell: (a) => a.author.display_name,
              },
            ]}
          />

          <h4 id="q-mine" tabIndex={-1}>
            {t("queue-mine-heading")}
          </h4>
          <p className="lp-note">{t("queue-mine-intro")}</p>
          <DataTable
            caption={t("queue-mine-heading")}
            captionHidden
            rows={mine}
            rowKey={(a) => `${a.project_id}/${a.id}`}
            empty={<p className="lp-prose">{t("queue-mine-none")}</p>}
            columns={[
              {
                key: "analysis",
                header: t("col-analysis"),
                rowHeader: true,
                sort: (a) => a.id,
                text: (a) => `${a.id} ${a.title}`,
                cell: (a) => (
                  <a href={href({ name: "analysis", pid: a.project_id, aid: a.id })}>
                    <span className="lp-code">{a.id}</span> {a.title}
                  </a>
                ),
              },
              {
                key: "project",
                header: t("col-project"),
                sort: (a) => a.projectName,
                cell: (a) => a.projectName,
              },
              {
                key: "status",
                header: t("col-status"),
                cell: (a) => <StatusBadge status={a.status} />,
              },
              {
                key: "created",
                header: t("col-created"),
                sort: (a) => a.created_at,
                cell: (a) => <Time value={a.created_at} />,
              },
            ]}
          />

          <h4 id="q-mentions" tabIndex={-1}>
            {t("queue-mentions-heading")}
          </h4>
          {mentions.length === 0 ? (
            <p className="lp-prose">{t("queue-mentions-none")}</p>
          ) : (
            <ul className="lp-list lp-list--cards">
              {mentions.map((n) => (
                <li key={n.id}>
                  <p>
                    {t("ntf-mention", { name: n.by.display_name, analysis: n.analysis_id })} ·{" "}
                    <span className="lp-note">
                      <Time value={n.at} />
                    </span>
                  </p>
                  <p className="lp-comment">{n.excerpt}</p>
                  <p>
                    <a href={href({ name: "analysis", pid: n.project_id, aid: n.analysis_id })}>
                      {t("ntf-open", { analysis: n.analysis_id })}
                    </a>
                  </p>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}

      {data !== null && readable && (
        <section className="lp-card" aria-labelledby="flags-title">
          <h3 id="flags-title">{t("dashboard-flags")}</h3>
          <p className="lp-note">{t("dashboard-flags-intro")}</p>
          <DataTable
            caption={t("dashboard-flags")}
            captionHidden
            rows={flags}
            rowKey={(f) => `${f.projectId}/${f.analysis.id}/${f.function_id}`}
            empty={<p className="lp-prose">{t("dashboard-flags-none")}</p>}
            columns={[
              {
                key: "function",
                header: t("col-function"),
                rowHeader: true,
                sort: (f) => f.function_id,
                text: (f) => `${f.function_id} ${f.function_name}`,
                cell: (f) => (
                  <>
                    <span className="lp-code">{f.function_id}</span> {f.function_name}
                  </>
                ),
              },
              {
                key: "verdict",
                header: t("col-verdict"),
                sort: (f) => (f.verdict === "unknown" ? 0 : 1),
                cell: (f) => <VerdictBadge verdict={f.verdict} size="sm" />,
              },
              {
                key: "analysis",
                header: t("col-analysis"),
                sort: (f) => f.analysis.id,
                text: (f) => `${f.analysis.id} ${f.analysis.title} ${f.projectName}`,
                cell: (f) => (
                  <a href={href({ name: "analysis", pid: f.projectId, aid: f.analysis.id })}>
                    <span className="lp-code">{f.analysis.id}</span> {f.analysis.title}
                  </a>
                ),
              },
              {
                key: "status",
                header: t("col-status"),
                cell: (f) => <StatusBadge status={f.analysis.status} />,
              },
            ]}
          />
        </section>
      )}

      {data !== null && data.projects.length > 0 && (
        <section aria-labelledby="dash-projects" className="lp-section">
          <h3 id="dash-projects">{t("dashboard-projects-heading")}</h3>
          <div className="lp-project-grid">
            {data.projects.map((p) => (
              <ProjectTile key={p.id} project={p} />
            ))}
          </div>
        </section>
      )}
    </main>
  );
}

function ProjectTile({ project: p }: { project: ProjectDashboard }) {
  const t = useT();
  const titleId = `dash-${p.id}`;
  return (
    <section className="lp-card lp-card--tight" aria-labelledby={titleId}>
      <h4 id={titleId}>
        <a href={href({ name: "project", pid: p.id })}>{p.name}</a>{" "}
        <span className="lp-muted lp-code">{p.id}</span>
      </h4>
      <p className="lp-muted">
        {t("project-my-roles", {
          roles:
            p.my_roles.length === 0
              ? t("roles-none")
              : p.my_roles.map((r) => t(`role-${r}`)).join(", "),
        })}
      </p>
      <h5 id={`${titleId}-counts`}>{t("dashboard-counts")}</h5>
      <dl className="lp-stats" aria-labelledby={`${titleId}-counts`}>
        {COUNTS.map((c) => (
          <div key={c.key}>
            <dt>{t(`status-${c.status}`)}</dt>
            <dd>{p.status_counts[c.key]}</dd>
          </div>
        ))}
      </dl>
      {!p.can_read && <p className="lp-note">{t("dashboard-admin-note")}</p>}
    </section>
  );
}
