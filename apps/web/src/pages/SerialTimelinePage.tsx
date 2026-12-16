// Serial timeline (PRD J6, FR-064; ADR-0040): every release a machine received, oldest
// first, from the logged serial assignments, with who recorded each one, when, and the
// reason of every move. The state is text ("In force" / "Earlier"), never colour alone.
import { useEffect, useState } from "react";
import { ApiError } from "../api/client";
import { releasesApi, type SerialView } from "../api/releases";
import { LoadError, PageHeader, Skeleton } from "../components/PageHeader";
import { TableWrap } from "../components/TableWrap";
import { useFormatTime } from "../components/Time";
import { useProjectName } from "../components/useProjectName";
import { useErrorText, useT } from "../i18n/useT";
import { href } from "../router";

export function SerialTimelinePage({ pid, serial }: { pid: string; serial: string }) {
  const t = useT();
  const fmt = useFormatTime();
  const errorText = useErrorText();
  const projectName = useProjectName(pid);
  const [view, setView] = useState<SerialView | null>(null);
  const [error, setError] = useState<string | null>(null);

  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let live = true;
    void attempt;
    setError(null);
    releasesApi
      .serial(pid, serial)
      .then((v) => {
        if (live) setView(v);
      })
      .catch((e: unknown) => {
        if (live) setError(errorText(e instanceof ApiError ? e.code : "server.internal"));
      });
    return () => {
      live = false;
    };
  }, [pid, serial, errorText, attempt]);

  useEffect(() => {
    document.title = `${t("serial-heading", { serial })} · LogicProof`;
  }, [serial, t]);

  const heading = t("serial-heading", { serial });
  const crumbs = [
    { label: t("projects-heading"), href: href({ name: "projects" }) },
    { label: projectName, href: href({ name: "project", pid }) },
    { label: t("releases-heading"), href: href({ name: "releases", pid }) },
    { label: serial },
  ];

  if (view === null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1} aria-busy={error === null}>
        <PageHeader crumbs={crumbs} title={error === null ? t("loading") : heading} />
        {error !== null ? (
          <LoadError message={error} retry={() => setAttempt((n) => n + 1)} />
        ) : (
          <Skeleton />
        )}
      </main>
    );
  }
  return (
    <main className="lp-main lp-main--wide" id="main" tabIndex={-1}>
      <PageHeader crumbs={crumbs} title={heading} intro={t("serial-intro")} />
      <TableWrap label={t("serial-table")}>
        <table className="lp-table">
          <caption>{t("serial-table")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("serial-col-seq")}</th>
              <th scope="col">{t("serial-col-release")}</th>
              <th scope="col">{t("serial-col-date")}</th>
              <th scope="col">{t("serial-col-recorded")}</th>
              <th scope="col">{t("serial-col-reason")}</th>
              <th scope="col">{t("serial-col-state")}</th>
            </tr>
          </thead>
          <tbody>
            {view.timeline.map((e) => (
              <tr key={e.seq}>
                <td className="lp-code">{e.seq}</td>
                <th scope="row">
                  {`${e.release_label} (${e.release_id})`}
                  {e.moved_from !== null && (
                    <span className="lp-muted">
                      {" "}
                      {t("serial-moved-from", { release: e.moved_from })}
                    </span>
                  )}
                </th>
                <td>{e.date}</td>
                <td title={e.at}>{t("releases-by", { at: fmt(e.at), name: e.by.display_name })}</td>
                <td>{e.reason ?? "—"}</td>
                <td>
                  {e.current ? (
                    <strong>{t("serial-state-current")}</strong>
                  ) : (
                    t("serial-state-earlier")
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableWrap>
      <p className="lp-note">
        <a href={href({ name: "releases", pid })}>{t("serial-back")}</a>
      </p>
    </main>
  );
}
