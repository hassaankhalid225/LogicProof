// Releases of a project (ADR-0040; PRD J5, FR-061..FR-069): the releases with their evidence
// packs, the approved changes waiting for a release with their recorded tests, the forms to
// record tests, create a release and assign serial numbers (FR-064), and the serial numbers
// in force with a link to each one's timeline (J6). Every refusal lists what is missing
// (FR-062). Tables have captions and header cells; every control has a visible label; errors
// are announced (role=alert) and successes are polite status messages.
import { type FormEvent, type ReactNode, useCallback, useEffect, useId, useState } from "react";
import { ApiError } from "../api/client";
import {
  type Assignment,
  type Candidate,
  type CreateRelease,
  EXPORT_METHODS,
  type ExportMethod,
  IDENT_KINDS,
  type IdentKind,
  MIN_RETENTION_YEARS,
  packUrl,
  type ReleaseInfo,
  type ReleasesView,
  releasesApi,
  type TestOutcome,
} from "../api/releases";
import { Banner } from "../components/Banner";
import { useConfirm } from "../components/ConfirmDialog";
import { DataTable } from "../components/DataTable";
import { PageHeader, Skeleton } from "../components/PageHeader";
import { TableWrap } from "../components/TableWrap";
import { useFormatTime } from "../components/Time";
import { useProjectName } from "../components/useProjectName";
import { useErrorText, useT } from "../i18n/useT";
import { href } from "../router";

/** A refusal: the message of its code and the server's list of missing items, if any. */
type Failure = { title: string; items: readonly string[]; code: string };

function useFailure(): (e: unknown) => Failure {
  const errorText = useErrorText();
  return useCallback(
    (e: unknown) =>
      e instanceof ApiError
        ? { title: errorText(e.code), items: e.violations, code: e.code }
        : { title: errorText("server.internal"), items: [], code: "server.internal" },
    [errorText],
  );
}

function FailureBanner({
  failure,
  id,
  retry,
}: {
  failure: Failure;
  id: string;
  retry?: () => void;
}) {
  const t = useT();
  return (
    <Banner kind="danger" title={failure.title} live id={id}>
      {retry !== undefined && (
        <p>
          <button type="button" className="lp-button" onClick={retry}>
            {t("retry")}
          </button>
        </p>
      )}
      {failure.items.length > 0 && (
        <>
          <p>{t("releases-missing", { count: failure.items.length })}</p>
          <ul>
            {failure.items.map((i) => (
              <li key={i}>{i}</li>
            ))}
          </ul>
        </>
      )}
    </Banner>
  );
}

const OUTCOMES: readonly TestOutcome[] = ["passed", "failed", "not-run"];

export function ReleasesPage({ pid }: { pid: string }) {
  const t = useT();
  const failure = useFailure();
  const [view, setView] = useState<ReleasesView | null>(null);
  const [serials, setSerials] = useState<Assignment[]>([]);
  const [error, setError] = useState<Failure | null>(null);
  // Successes are announced here, outside the forms: a form can disappear after it succeeds
  // (the last waiting change was released).
  const [notice, setNotice] = useState("");
  const errorId = useId();
  const projectName = useProjectName(pid);

  const load = useCallback(() => {
    Promise.all([releasesApi.list(pid), releasesApi.serials(pid)])
      .then(([v, s]) => {
        setView(v);
        setSerials(s);
        setError(null);
      })
      .catch((e: unknown) => setError(failure(e)));
  }, [pid, failure]);

  useEffect(load, [load]);

  const done = useCallback(
    (message: string) => {
      setNotice(message);
      load();
    },
    [load],
  );

  const crumbs = [
    { label: t("projects-heading"), href: href({ name: "projects" }) },
    { label: projectName, href: href({ name: "project", pid }) },
    { label: t("releases-heading") },
  ];

  if (view === null) {
    return (
      <main className="lp-main" id="main" tabIndex={-1} aria-busy={error === null}>
        <PageHeader crumbs={crumbs} title={error === null ? t("loading") : t("releases-heading")} />
        {error !== null ? (
          <FailureBanner failure={error} id={errorId} retry={load} />
        ) : (
          <Skeleton />
        )}
      </main>
    );
  }
  const open = view.candidates.filter((c) => c.approved && c.released_in === null);
  const jump = (id: string) => () => {
    const h = document.getElementById(id);
    h?.scrollIntoView?.({ block: "start" });
    h?.focus();
  };
  return (
    <main className="lp-main lp-main--wide" id="main" tabIndex={-1}>
      <PageHeader
        crumbs={crumbs}
        title={t("releases-heading")}
        intro={t("releases-intro")}
        actions={
          view.can_release && open.length > 0 ? (
            <button
              type="button"
              className="lp-button lp-button--primary"
              onClick={jump("release-create-title")}
            >
              {t("releases-go-create")}
            </button>
          ) : undefined
        }
      />
      {error !== null && <FailureBanner failure={error} id={errorId} retry={load} />}
      <p className="lp-note" role="status">
        {notice}
      </p>

      <section className="lp-card" aria-labelledby="releases-list">
        <h3 id="releases-list" tabIndex={-1}>
          {t("releases-heading")}
        </h3>
        {view.releases.length === 0 ? (
          <p className="lp-prose">{t("releases-none")}</p>
        ) : (
          <ReleasesTable pid={pid} releases={view.releases} />
        )}
        <p className="lp-note">{t("releases-verify-note")}</p>
      </section>

      <section className="lp-card" aria-labelledby="releases-candidates">
        <h3 id="releases-candidates">{t("releases-candidates-heading")}</h3>
        {open.length === 0 ? (
          <p className="lp-prose">{t("releases-candidates-none")}</p>
        ) : (
          <CandidatesTable pid={pid} candidates={open} />
        )}
      </section>

      {view.can_record_tests && open.length > 0 && (
        <RecordTestsForm pid={pid} candidates={open} onDone={done} />
      )}
      {view.can_release && open.length > 0 && (
        <CreateReleaseForm
          pid={pid}
          candidates={open}
          defaultRetention={view.default_retention_years}
          onDone={done}
        />
      )}
      {view.can_release && view.releases.some((r) => r.archived_at === null) && (
        <AssignSerialsForm
          pid={pid}
          releases={view.releases.filter((r) => r.archived_at === null)}
          onDone={done}
        />
      )}

      <section className="lp-card" aria-labelledby="releases-serials">
        <h3 id="releases-serials">{t("releases-current-heading")}</h3>
        {serials.length === 0 ? (
          <p className="lp-prose">{t("releases-current-none")}</p>
        ) : (
          <DataTable
            caption={t("releases-current-table")}
            rows={serials}
            rowKey={(s) => s.serial}
            filterLabel={t("releases-serials-filter")}
            empty={<p className="lp-prose">{t("releases-current-none")}</p>}
            columns={[
              {
                key: "serial",
                header: t("releases-col-serial"),
                rowHeader: true,
                sort: (s) => s.serial,
                cell: (s) => (
                  <a className="lp-code" href={href({ name: "serial", pid, serial: s.serial })}>
                    {s.serial}
                  </a>
                ),
              },
              {
                key: "release",
                header: t("releases-col-release"),
                sort: (s) => s.release_label,
                text: (s) => `${s.release_label} ${s.release_id}`,
                cell: (s) => `${s.release_label} (${s.release_id})`,
              },
              {
                key: "date",
                header: t("releases-col-date"),
                sort: (s) => s.date,
                cell: (s) => s.date,
              },
            ]}
          />
        )}
      </section>
    </main>
  );
}

function ReleasesTable({ pid, releases }: { pid: string; releases: ReleaseInfo[] }) {
  const t = useT();
  const fmt = useFormatTime();
  return (
    <DataTable
      caption={t("releases-table")}
      rows={releases}
      rowKey={(r) => r.id}
      filterLabel={releases.length > 5 ? t("releases-filter") : undefined}
      empty={<p className="lp-prose">{t("releases-none")}</p>}
      columns={[
        {
          key: "label",
          header: t("releases-col-label"),
          rowHeader: true,
          sort: (r) => r.label,
          text: (r) => `${r.label} ${r.id}`,
          cell: (r) => (
            <>
              {r.label} <span className="lp-muted lp-code">({r.id})</span>
            </>
          ),
        },
        {
          key: "released",
          header: t("releases-col-released"),
          sort: (r) => r.released_at,
          text: (r) => r.released_by.display_name,
          cell: (r) => (
            <span title={r.released_at}>
              {t("releases-by", { at: fmt(r.released_at), name: r.released_by.display_name })}
            </span>
          ),
        },
        {
          key: "changes",
          header: t("releases-col-changes"),
          text: (r) => r.changes.map((c) => `${c.analysis_id} ${c.title}`).join(" "),
          cell: (r) => (
            <ul className="lp-list">
              {r.changes.map((c) => (
                <li key={c.analysis_id}>
                  <a href={href({ name: "analysis", pid, aid: c.analysis_id })}>{c.analysis_id}</a>{" "}
                  {c.title}
                </li>
              ))}
            </ul>
          ),
        },
        {
          key: "serials",
          header: t("releases-col-serials"),
          text: (r) => r.serials.join(" "),
          cell: (r) => (
            <span className="lp-code">{r.serials.length === 0 ? "—" : r.serials.join(", ")}</span>
          ),
        },
        {
          key: "retention",
          header: t("releases-col-retention"),
          sort: (r) => r.retention_until,
          cell: (r) => `${r.retention_until} (${r.retention_years})`,
        },
        {
          key: "pack",
          header: t("releases-col-pack"),
          cell: (r) => (
            <>
              <a className="lp-code" href={packUrl(pid, r.id)} download>
                {t("releases-download", { pack: r.pack_id })}
              </a>
              {r.archived_at !== null && (
                <p className="lp-note">{t("releases-archived", { at: fmt(r.archived_at) })}</p>
              )}
            </>
          ),
        },
      ]}
    />
  );
}

function CandidatesTable({ pid, candidates }: { pid: string; candidates: Candidate[] }) {
  const t = useT();
  const fmt = useFormatTime();
  return (
    <TableWrap label={t("releases-candidates-table")}>
      <table className="lp-table">
        <caption>{t("releases-candidates-table")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("releases-col-change")}</th>
            <th scope="col">{t("releases-col-suggested")}</th>
            <th scope="col">{t("releases-col-tests")}</th>
          </tr>
        </thead>
        <tbody>
          {candidates.map((c) => (
            <tr key={c.analysis_id}>
              <th scope="row">
                <a href={href({ name: "analysis", pid, aid: c.analysis_id })}>{c.analysis_id}</a>{" "}
                {c.title}
              </th>
              <td className="lp-code">
                {c.suggested_tests.length === 0
                  ? "—"
                  : c.suggested_tests.map((s) => s.id).join(", ")}
              </td>
              <td>
                {c.tests === null ? (
                  <strong>{t("releases-tests-none")}</strong>
                ) : (
                  <>
                    <p>
                      {t("releases-tests-recorded", {
                        at: fmt(c.tests.recorded_at),
                        name: c.tests.recorded_by.display_name,
                      })}
                    </p>
                    <ul className="lp-list">
                      {c.tests.tests.map((e) => (
                        <li key={e.test_id}>
                          <span className="lp-code">{e.test_id}</span>
                          {`: ${t(`releases-outcome-${e.outcome}`)} (${e.reference})`}
                        </li>
                      ))}
                    </ul>
                  </>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </TableWrap>
  );
}

type TestRow = {
  test_id: string;
  title: string;
  outcome: TestOutcome;
  reference: string;
  note: string;
};

function rowsFor(c: Candidate | undefined): TestRow[] {
  if (c === undefined) return [];
  return c.suggested_tests.map((s) => {
    const had = c.tests?.tests.find((e) => e.test_id === s.id);
    return {
      test_id: s.id,
      title: s.title,
      outcome: had?.outcome ?? "passed",
      reference: had?.reference ?? "",
      note: had?.note ?? "",
    };
  });
}

function RecordTestsForm({
  pid,
  candidates,
  onDone,
}: {
  pid: string;
  candidates: Candidate[];
  onDone: (message: string) => void;
}) {
  const t = useT();
  const failure = useFailure();
  const id = useId();
  const [aid, setAid] = useState(candidates[0]?.analysis_id ?? "");
  const current = candidates.find((c) => c.analysis_id === aid) ?? candidates[0];
  const [rows, setRows] = useState<TestRow[]>(() => rowsFor(current));
  const [acceptance, setAcceptance] = useState(current?.tests?.acceptance_confirmed ?? false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<Failure | null>(null);

  function choose(next: string) {
    setAid(next);
    const c = candidates.find((x) => x.analysis_id === next);
    setRows(rowsFor(c));
    setAcceptance(c?.tests?.acceptance_confirmed ?? false);
    setError(null);
  }

  function update(i: number, patch: Partial<TestRow>) {
    setRows(rows.map((r, j) => (j === i ? { ...r, ...patch } : r)));
  }

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (current === undefined) return;
    setBusy(true);
    setError(null);
    try {
      await releasesApi.recordTests(pid, current.analysis_id, {
        acceptance_confirmed: acceptance,
        tests: rows.map((r) => ({
          test_id: r.test_id,
          outcome: r.outcome,
          reference: r.reference,
          note: r.note,
        })),
      });
      onDone(t("releases-tests-saved", { change: current.analysis_id }));
    } catch (err) {
      setError(failure(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="lp-card" aria-labelledby={`${id}-h`}>
      <h3 id={`${id}-h`}>{t("releases-tests-heading")}</h3>
      <p className="lp-prose">{t("releases-tests-intro")}</p>
      {error !== null && <FailureBanner failure={error} id={`${id}-err`} />}
      <form className="lp-form" onSubmit={submit} noValidate>
        <div className="lp-field">
          <label htmlFor={`${id}-change`}>{t("releases-tests-change")}</label>
          <select
            id={`${id}-change`}
            className="lp-input"
            value={current?.analysis_id ?? ""}
            onChange={(e) => choose(e.target.value)}
          >
            {candidates.map((c) => (
              <option key={c.analysis_id} value={c.analysis_id}>
                {`${c.analysis_id} ${c.title}`}
              </option>
            ))}
          </select>
        </div>
        {rows.length === 0 ? (
          <p className="lp-note">{t("releases-tests-empty")}</p>
        ) : (
          <TableWrap label={t("releases-tests-table")}>
            <table className="lp-table">
              <caption>{t("releases-tests-table")}</caption>
              <thead>
                <tr>
                  <th scope="col" id={`${id}-c-test`}>
                    {t("releases-col-test")}
                  </th>
                  <th scope="col" id={`${id}-c-outcome`}>
                    {t("releases-col-outcome")}
                  </th>
                  <th scope="col" id={`${id}-c-ref`}>
                    {t("releases-col-reference")}
                  </th>
                  <th scope="col" id={`${id}-c-note`}>
                    {t("releases-col-note")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r, i) => {
                  const rowId = `${id}-r${i}`;
                  return (
                    <tr key={r.test_id}>
                      <th scope="row" id={rowId}>
                        <span className="lp-code">{r.test_id}</span> {r.title}
                      </th>
                      <td>
                        <select
                          className="lp-input"
                          aria-labelledby={`${id}-c-outcome ${rowId}`}
                          value={r.outcome}
                          onChange={(e) => update(i, { outcome: e.target.value as TestOutcome })}
                        >
                          {OUTCOMES.map((o) => (
                            <option key={o} value={o}>
                              {t(`releases-outcome-${o}`)}
                            </option>
                          ))}
                        </select>
                      </td>
                      <td>
                        <input
                          className="lp-input"
                          aria-labelledby={`${id}-c-ref ${rowId}`}
                          value={r.reference}
                          onChange={(e) => update(i, { reference: e.target.value })}
                          autoComplete="off"
                        />
                      </td>
                      <td>
                        <input
                          className="lp-input"
                          aria-labelledby={`${id}-c-note ${rowId}`}
                          value={r.note}
                          onChange={(e) => update(i, { note: e.target.value })}
                          autoComplete="off"
                        />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </TableWrap>
        )}
        <div className="lp-check">
          <input
            type="checkbox"
            id={`${id}-acc`}
            checked={acceptance}
            onChange={(e) => setAcceptance(e.target.checked)}
          />
          <label htmlFor={`${id}-acc`}>{t("releases-tests-acceptance")}</label>
        </div>
        <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
          {t("releases-tests-submit")}
        </button>
      </form>
    </section>
  );
}

type SigRow = { name: string; value: string; source: string };
type IdentRow = { name: string; kind: IdentKind; version: string; file: string };

function CreateReleaseForm({
  pid,
  candidates,
  defaultRetention,
  onDone,
}: {
  pid: string;
  candidates: Candidate[];
  defaultRetention: number;
  onDone: (message: string) => void;
}) {
  const t = useT();
  const confirm = useConfirm();
  const failure = useFailure();
  const id = useId();
  const [form, setForm] = useState({
    label: "",
    manufacturer: "",
    machine_type: "",
    engineering_tool: "",
  });
  const [language, setLanguage] = useState<"en" | "de">("en");
  const [method, setMethod] = useState<ExportMethod>("user-export");
  const [retention, setRetention] = useState(String(defaultRetention));
  const [picked, setPicked] = useState<string[]>(() => candidates.map((c) => c.analysis_id));
  const [sigs, setSigs] = useState<SigRow[]>([{ name: "", value: "", source: "" }]);
  const [idents, setIdents] = useState<IdentRow[]>([
    { name: "", kind: "program", version: "", file: "" },
  ]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<Failure | null>(null);

  async function submit(e: FormEvent) {
    e.preventDefault();
    // A release is permanent (DELETE is always refused): say so before it is made. With a
    // required field empty the server refuses anyway and lists everything that is missing.
    const chosen = candidates.filter((c) => picked.includes(c.analysis_id));
    const complete = [form.label, form.manufacturer, form.machine_type].every(
      (v) => v.trim() !== "",
    );
    const ok =
      !complete ||
      (await confirm({
        title: t("confirm-release-title", { label: form.label.trim() === "" ? "—" : form.label }),
        body: [
          t("confirm-release-body", {
            n: chosen.length,
            ids: chosen.map((c) => c.analysis_id).join(", ") || "—",
          }),
          t("confirm-release-permanent"),
        ],
        confirmLabel: t("confirm-release-ok"),
      }));
    if (!ok) return;
    setBusy(true);
    setError(null);
    const years = Number.parseInt(retention, 10);
    const body: CreateRelease = {
      label: form.label,
      manufacturer: form.manufacturer,
      machine_type: form.machine_type,
      language,
      export_method: method,
      signatures: sigs.filter((s) => s.name + s.value + s.source !== ""),
      identification: idents
        .filter((r) => r.name + r.version + r.file !== "")
        .map((r) => ({
          name: r.name,
          kind: r.kind,
          version: r.version,
          ...(r.file.trim() === "" ? {} : { file: r.file.trim() }),
        })),
      // Oldest first, as the candidates are listed.
      analyses: candidates.map((c) => c.analysis_id).filter((a) => picked.includes(a)),
      ...(form.engineering_tool.trim() === ""
        ? {}
        : { engineering_tool: form.engineering_tool.trim() }),
      ...(Number.isNaN(years) ? {} : { retention_years: years }),
    };
    try {
      const r = await releasesApi.create(pid, body);
      onDone(t("releases-created", { label: r.label, pack: r.pack_id }));
    } catch (err) {
      setError(failure(err));
    } finally {
      setBusy(false);
    }
  }

  const text = (k: keyof typeof form, msg: string, optional = false) => (
    <div className="lp-field" key={k}>
      <label htmlFor={`${id}-${k}`}>
        {t(msg)} {optional ? t("optional") : t("required")}
      </label>
      <input
        id={`${id}-${k}`}
        className="lp-input"
        value={form[k]}
        onChange={(e) => setForm({ ...form, [k]: e.target.value })}
        autoComplete="off"
      />
    </div>
  );

  return (
    <section className="lp-card" aria-labelledby="release-create-title">
      <h3 id="release-create-title" tabIndex={-1}>
        {t("releases-create-heading")}
      </h3>
      <p className="lp-prose">{t("releases-create-intro")}</p>
      {error !== null && <FailureBanner failure={error} id={`${id}-err`} />}
      <form className="lp-form" onSubmit={submit} noValidate>
        {text("label", "releases-field-label")}
        {text("manufacturer", "releases-field-manufacturer")}
        {text("machine_type", "releases-field-machine-type")}
        <div className="lp-field">
          <label htmlFor={`${id}-lang`}>{t("releases-field-language")}</label>
          <select
            id={`${id}-lang`}
            className="lp-input"
            value={language}
            onChange={(e) => setLanguage(e.target.value === "de" ? "de" : "en")}
          >
            <option value="en" lang="en">
              English
            </option>
            <option value="de" lang="de">
              Deutsch
            </option>
          </select>
        </div>
        <div className="lp-field">
          <label htmlFor={`${id}-method`}>{t("releases-field-export-method")}</label>
          <select
            id={`${id}-method`}
            className="lp-input"
            value={method}
            onChange={(e) => setMethod(e.target.value as ExportMethod)}
          >
            {EXPORT_METHODS.map((m) => (
              <option key={m} value={m}>
                {t(`releases-export-${m}`)}
              </option>
            ))}
          </select>
        </div>
        {text("engineering_tool", "releases-field-tool", true)}
        <div className="lp-field">
          <label htmlFor={`${id}-ret`}>
            {t("releases-field-retention", { min: MIN_RETENTION_YEARS })}
          </label>
          <input
            id={`${id}-ret`}
            className="lp-input"
            type="number"
            min={MIN_RETENTION_YEARS}
            step={1}
            inputMode="numeric"
            value={retention}
            onChange={(e) => setRetention(e.target.value)}
          />
        </div>

        <fieldset className="lp-fieldset">
          <legend>{t("releases-field-changes")}</legend>
          {candidates.map((c) => (
            <div className="lp-check" key={c.analysis_id}>
              <input
                type="checkbox"
                id={`${id}-a-${c.analysis_id}`}
                checked={picked.includes(c.analysis_id)}
                onChange={(e) =>
                  setPicked(
                    e.target.checked
                      ? [...picked, c.analysis_id]
                      : picked.filter((a) => a !== c.analysis_id),
                  )
                }
              />
              <label htmlFor={`${id}-a-${c.analysis_id}`}>{`${c.analysis_id} ${c.title}`}</label>
            </div>
          ))}
        </fieldset>

        <fieldset className="lp-fieldset">
          <legend>{t("releases-signatures")}</legend>
          <p className="lp-note">{t("releases-signatures-intro")}</p>
          {sigs.map((s, i) => (
            <RowFieldset
              // Rows have no identity of their own; they are edited in place.
              // biome-ignore lint/suspicious/noArrayIndexKey: positional rows
              key={i}
              n={i + 1}
              onRemove={sigs.length > 1 ? () => setSigs(sigs.filter((_, j) => j !== i)) : null}
            >
              {(["name", "value", "source"] as const).map((k) => (
                <div className="lp-field" key={k}>
                  <label htmlFor={`${id}-s${i}-${k}`}>{t(`releases-sig-${k}`)}</label>
                  <input
                    id={`${id}-s${i}-${k}`}
                    className={k === "value" ? "lp-input lp-code" : "lp-input"}
                    value={s[k]}
                    onChange={(e) =>
                      setSigs(sigs.map((x, j) => (j === i ? { ...x, [k]: e.target.value } : x)))
                    }
                    autoComplete="off"
                    spellCheck={false}
                  />
                </div>
              ))}
            </RowFieldset>
          ))}
          <button
            type="button"
            className="lp-button"
            onClick={() => setSigs([...sigs, { name: "", value: "", source: "" }])}
          >
            {t("releases-row-add")}
          </button>
        </fieldset>

        <fieldset className="lp-fieldset">
          <legend>{t("releases-ident")}</legend>
          <p className="lp-note">{t("releases-ident-intro")}</p>
          {idents.map((r, i) => (
            <RowFieldset
              // biome-ignore lint/suspicious/noArrayIndexKey: positional rows
              key={i}
              n={i + 1}
              onRemove={
                idents.length > 1 ? () => setIdents(idents.filter((_, j) => j !== i)) : null
              }
            >
              <div className="lp-field">
                <label htmlFor={`${id}-i${i}-name`}>{t("releases-ident-name")}</label>
                <input
                  id={`${id}-i${i}-name`}
                  className="lp-input"
                  value={r.name}
                  onChange={(e) =>
                    setIdents(idents.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))
                  }
                  autoComplete="off"
                />
              </div>
              <div className="lp-field">
                <label htmlFor={`${id}-i${i}-kind`}>{t("releases-ident-kind")}</label>
                <select
                  id={`${id}-i${i}-kind`}
                  className="lp-input"
                  value={r.kind}
                  onChange={(e) =>
                    setIdents(
                      idents.map((x, j) =>
                        j === i ? { ...x, kind: e.target.value as IdentKind } : x,
                      ),
                    )
                  }
                >
                  {IDENT_KINDS.map((k) => (
                    <option key={k} value={k}>
                      {t(`releases-ident-kind-${k}`)}
                    </option>
                  ))}
                </select>
              </div>
              <div className="lp-field">
                <label htmlFor={`${id}-i${i}-version`}>{t("releases-ident-version")}</label>
                <input
                  id={`${id}-i${i}-version`}
                  className="lp-input"
                  value={r.version}
                  onChange={(e) =>
                    setIdents(
                      idents.map((x, j) => (j === i ? { ...x, version: e.target.value } : x)),
                    )
                  }
                  autoComplete="off"
                />
              </div>
              <div className="lp-field">
                <label htmlFor={`${id}-i${i}-file`}>
                  {t("releases-ident-file")} {t("optional")}
                </label>
                <input
                  id={`${id}-i${i}-file`}
                  className="lp-input lp-code"
                  value={r.file}
                  onChange={(e) =>
                    setIdents(idents.map((x, j) => (j === i ? { ...x, file: e.target.value } : x)))
                  }
                  autoComplete="off"
                  spellCheck={false}
                />
              </div>
            </RowFieldset>
          ))}
          <button
            type="button"
            className="lp-button"
            onClick={() =>
              setIdents([...idents, { name: "", kind: "program", version: "", file: "" }])
            }
          >
            {t("releases-row-add")}
          </button>
        </fieldset>

        <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
          {t("releases-create-submit")}
        </button>
      </form>
    </section>
  );
}

function RowFieldset({
  n,
  onRemove,
  children,
}: {
  n: number;
  onRemove: (() => void) | null;
  children: ReactNode;
}) {
  const t = useT();
  return (
    <fieldset className="lp-fieldset">
      <legend>{t("releases-row", { n })}</legend>
      {children}
      {onRemove !== null && (
        <button type="button" className="lp-button" onClick={onRemove}>
          {t("releases-row-remove", { n })}
        </button>
      )}
    </fieldset>
  );
}

function AssignSerialsForm({
  pid,
  releases,
  onDone,
}: {
  pid: string;
  releases: ReleaseInfo[];
  onDone: (message: string) => void;
}) {
  const t = useT();
  const failure = useFailure();
  const id = useId();
  const [rid, setRid] = useState(releases[0]?.id ?? "");
  const [spec, setSpec] = useState("");
  const [date, setDate] = useState("");
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const needsReason = error?.code === "serial.reason-required" || error?.code === "serial.reason";

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const r = await releasesApi.assignSerials(pid, rid, {
        serials: spec,
        date,
        ...(reason.trim() === "" ? {} : { reason: reason.trim() }),
      });
      setSpec("");
      setReason("");
      onDone(t("releases-serials-assigned", { count: r.assigned.length }));
    } catch (err) {
      const f = failure(err);
      setError(f);
      if (f.code === "serial.reason-required") {
        document.getElementById(`${id}-reason`)?.focus();
      }
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="lp-card" aria-labelledby={`${id}-h`}>
      <h3 id={`${id}-h`}>{t("releases-serials-heading")}</h3>
      <p className="lp-prose">{t("releases-serials-intro")}</p>
      {error !== null && error.code !== "serial.reason-required" && (
        <FailureBanner failure={error} id={`${id}-err`} />
      )}
      {error?.code === "serial.reason-required" && (
        <Banner kind="warning" title={error.title} live id={`${id}-err`}>
          <p>{t("releases-serials-moving")}</p>
          <ul>
            {error.items.map((i) => (
              <li key={i} className="lp-code">
                {i}
              </li>
            ))}
          </ul>
        </Banner>
      )}
      <form className="lp-form" onSubmit={submit} noValidate>
        <div className="lp-field">
          <label htmlFor={`${id}-rel`}>{t("releases-serials-release")}</label>
          <select
            id={`${id}-rel`}
            className="lp-input"
            value={rid}
            onChange={(e) => setRid(e.target.value)}
          >
            {releases.map((r) => (
              <option key={r.id} value={r.id}>
                {`${r.label} (${r.id})`}
              </option>
            ))}
          </select>
        </div>
        <div className="lp-field">
          <label htmlFor={`${id}-spec`}>
            {t("releases-serials-field")} {t("required")}
          </label>
          <input
            id={`${id}-spec`}
            className="lp-input lp-code"
            value={spec}
            onChange={(e) => setSpec(e.target.value)}
            autoComplete="off"
            spellCheck={false}
            aria-invalid={error?.code === "serial.invalid" || undefined}
          />
        </div>
        <div className="lp-field">
          <label htmlFor={`${id}-date`}>
            {t("releases-serials-date")} {t("required")}
          </label>
          <input
            id={`${id}-date`}
            className="lp-input lp-code"
            value={date}
            onChange={(e) => setDate(e.target.value)}
            inputMode="numeric"
            autoComplete="off"
            placeholder="2026-12-16"
            aria-invalid={error?.code === "serial.date" || undefined}
          />
        </div>
        <div className="lp-field">
          <label htmlFor={`${id}-reason`}>
            {t("releases-serials-reason")} {needsReason ? t("required") : t("optional")}
          </label>
          <textarea
            id={`${id}-reason`}
            className="lp-input lp-textarea"
            rows={3}
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            aria-invalid={needsReason || undefined}
            aria-describedby={needsReason ? `${id}-err` : undefined}
          />
        </div>
        <button type="submit" className="lp-button lp-button--primary" aria-busy={busy}>
          {t("releases-serials-submit")}
        </button>
      </form>
    </section>
  );
}
