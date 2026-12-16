// Serial timeline (PRD J6, FR-064; ADR-0040): every release a machine received, oldest
// first, from the logged serial assignments, with who recorded each one, when, and the
// reason of every move. The state is text ("In force" / "Earlier"), never colour alone.
import { useEffect, useId, useState } from "react";
import { ApiError } from "../api/client";
import { releasesApi, type SerialView } from "../api/releases";
import { Banner } from "../components/Banner";
import { TableWrap } from "../components/TableWrap";
import { useErrorText, useT } from "../i18n/useT";
import { href } from "../router";

export function SerialTimelinePage({ pid, serial }: { pid: string; serial: string }) {
  const t = useT();
  const errorText = useErrorText();
  const errorId = useId();
  const [view, setView] = useState<SerialView | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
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
  }, [pid, serial, errorText]);

  useEffect(() => {
    document.title = `${t("serial-heading", { serial })} · LogicProof`;
  }, [serial, t]);

  const heading = t("serial-heading", { serial });
  const breadcrumb = (
    <nav aria-label={t("breadcrumb-label")} className="lp-breadcrumb">
      <ol>
        <li>
          <a href={href({ name: "projects" })}>{t("projects-heading")}</a>
        </li>
        <li>
          <a href={href({ name: "project", pid })}>{pid}</a>
        </li>
        <li>
          <a href={href({ name: "releases", pid })}>{t("releases-heading")}</a>
        </li>
        <li aria-current="page">{serial}</li>
      </ol>
    </nav>
  );

  if (view === null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1} aria-busy={error === null}>
        {breadcrumb}
        <h2>{error === null ? t("loading") : heading}</h2>
        {error !== null && <Banner kind="danger" title={error} live id={errorId} />}
      </main>
    );
  }
  return (
    <main className="lp-main lp-main--wide" id="main" tabIndex={-1}>
      {breadcrumb}
      <h2>{heading}</h2>
      <p className="lp-prose">{t("serial-intro")}</p>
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
                <td>{t("releases-by", { at: e.at, name: e.by.display_name })}</td>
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
