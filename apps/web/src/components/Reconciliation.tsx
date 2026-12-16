import type {
  AnalysisInputs,
  ImpactDoc,
  Reconciliation,
  ReconFinding,
  VendorEntry,
} from "../api/types";
import { useT } from "../i18n/useT";
import { Hash } from "./Badges";

/**
 * Status of one block in the reconciliation with the typed vendor-compare list (WEB-09,
 * ANALYSIS_SPEC §i). `only-vendor` = R1, `only-logicproof` = R2, `no-match` = R3,
 * `signature` = R4; `matched` = listed and seen; `out-of-scope` = LogicProof sees a change in
 * a block outside the compare filter (derived on this page from the change list: the
 * reconciliation output does not list those blocks).
 */
export type ReconStatus =
  "only-vendor" | "only-logicproof" | "no-match" | "signature" | "matched" | "out-of-scope";

export const RECON_ORDER: readonly ReconStatus[] = [
  "only-vendor",
  "only-logicproof",
  "no-match",
  "signature",
  "matched",
  "out-of-scope",
];

const GLYPH: Record<ReconStatus, string> = {
  "only-vendor": "≠",
  "only-logicproof": "≠",
  "no-match": "?",
  signature: "≠",
  matched: "=",
  "out-of-scope": "–",
};

const KIND: Record<string, ReconStatus> = {
  R1: "only-vendor",
  R2: "only-logicproof",
  R3: "no-match",
  R4: "signature",
};

/** Message key per compare filter (the vendor's filter names, VENDOR_COMPARE_FORMAT.md). */
const FILTERS: Record<string, string> = {
  "f-blocks": "recon-filter-f-blocks",
  "f-blocks-relevant-for-certification": "recon-filter-f-cert",
  "standard-blocks": "recon-filter-standard-blocks",
  all: "recon-filter-all",
};

export interface ReconRow {
  status: ReconStatus;
  /** Block name, or `collective F-signature` for R4. */
  name: string;
  /** What LogicProof sees (engine text, English). */
  seen: string[];
  /** Candidate explanations (engine text, English); never applied automatically. */
  candidates: string[];
  /** The typed entry for this block, when the list names it. */
  listed: VendorEntry | null;
}

function findingRow(f: ReconFinding, listed: Map<string, VendorEntry>): ReconRow {
  return {
    status: KIND[f.kind] ?? "no-match",
    name: f.subject,
    seen: [f.text],
    candidates: f.candidates,
    listed: listed.get(f.subject) ?? null,
  };
}

/**
 * Every block the reconciliation speaks about, in reviewing order (differences first). Blocks
 * outside the compare filter are the units with a semantic change in the diff that the
 * reconciliation neither matched nor flagged.
 */
export function reconRows(recon: Reconciliation, impact: ImpactDoc): ReconRow[] {
  const listed = new Map(recon.input.changed.map((e) => [e.name, e]));
  const rows: ReconRow[] = recon.findings.map((f) => findingRow(f, listed));
  for (const [name, reasons] of Object.entries(recon.matched)) {
    rows.push({
      status: "matched",
      name,
      seen: reasons,
      candidates: [],
      listed: listed.get(name) ?? null,
    });
  }
  const covered = new Set(rows.map((r) => r.name));
  const outside = new Map<string, Set<string>>();
  for (const c of impact.diff.changes) {
    if (c.semantic === false) continue;
    const e = c.element_new ?? c.element_old;
    if (e === undefined || e.unit === undefined || e.name === undefined) continue;
    if (covered.has(e.name)) continue;
    const cats = outside.get(e.name) ?? new Set<string>();
    for (const cat of c.categories) cats.add(cat);
    outside.set(e.name, cats);
  }
  for (const [name, cats] of outside) {
    rows.push({
      status: "out-of-scope",
      name,
      seen: [...cats].sort(),
      candidates: [],
      listed: null,
    });
  }
  const rank = (s: ReconStatus) => RECON_ORDER.indexOf(s);
  return rows.sort((a, b) => rank(a.status) - rank(b.status) || a.name.localeCompare(b.name));
}

/** Glyph + text (+ colour): never colour alone (WCAG 1.4.1). */
export function ReconBadge({ status }: { status: ReconStatus }) {
  const t = useT();
  return (
    <span className={`lp-recon-badge lp-recon-badge--${status}`}>
      <span aria-hidden="true">{GLYPH[status]}</span>
      <span>{t(`recon-status-${status}`)}</span>
    </span>
  );
}

function sikName(sik: string): string {
  const tail = sik.split("/").pop() ?? sik;
  const i = tail.indexOf(":");
  const name = i < 0 ? tail : tail.slice(i + 1);
  return name.replace(/^::/, "").replaceAll("::", ".");
}

/** The number of blocking differences in a reconciliation (R1–R4). */
export function blockingCount(recon: Reconciliation | undefined): number {
  return recon?.findings.length ?? 0;
}

/**
 * The reconciliation section of the analysis page (WEB-09): the typed list and who typed it,
 * each block's status, what it means for the reviewer, and how the signed record binds the
 * list (record-binding/2).
 */
export function ReconciliationView({
  recon,
  reconHash,
  impact,
  inputs,
  headingId,
}: {
  recon: Reconciliation | undefined;
  reconHash: string | undefined;
  impact: ImpactDoc;
  inputs: AnalysisInputs;
  headingId: string;
}) {
  const t = useT();
  const vendorPath = inputs.vendor_compare_path ?? null;
  if (recon === undefined || vendorPath === null) {
    return (
      <section aria-labelledby={headingId} className="lp-section">
        <h3 id={headingId} tabIndex={-1}>
          {t("recon-heading")}
        </h3>
        <p className="lp-prose">{t("recon-none")}</p>
      </section>
    );
  }
  const rows = reconRows(recon, impact);
  const typist = inputs.vendor_compare_typist ?? null;
  const filter = recon.input.filter;
  const counts = RECON_ORDER.map((s) => [s, rows.filter((r) => r.status === s).length] as const);
  const sigOld = recon.input.collective_signature_old;
  const sigNew = recon.input.collective_signature_new;
  return (
    <section aria-labelledby={headingId} className="lp-section lp-recon">
      <h3 id={headingId} tabIndex={-1}>
        {t("recon-heading")}
      </h3>
      <p className="lp-prose">{t("recon-intro")}</p>

      <dl className="lp-meta">
        <div>
          <dt>{t("recon-typed-by")}</dt>
          <dd>
            {typist !== null
              ? t("recon-typed-by-author", { name: typist.display_name })
              : t("recon-typed-by-stated", { name: inputs.vendor_compare_typed_by ?? "" })}
          </dd>
        </div>
        <div>
          <dt>{t("recon-filter")}</dt>
          <dd>
            {FILTERS[filter] !== undefined ? t(FILTERS[filter]) : filter} (
            <code className="lp-code">{filter}</code>)
          </dd>
        </div>
        <div>
          <dt>{t("recon-listed")}</dt>
          <dd>{t("recon-listed-n", { n: recon.input.changed.length })}</dd>
        </div>
        {recon.input.source !== undefined && (
          <div>
            <dt>{t("recon-source")}</dt>
            <dd>{recon.input.source}</dd>
          </div>
        )}
        {sigOld !== undefined && sigNew !== undefined && (
          <div>
            <dt>{t("recon-signatures")}</dt>
            <dd>
              <code className="lp-code">{sigOld}</code> <span aria-hidden="true">→</span>
              <span className="lp-visually-hidden">{t("recon-to")}</span>{" "}
              <code className="lp-code">{sigNew}</code>
            </dd>
          </div>
        )}
      </dl>

      {recon.findings.length > 0 ? (
        <div className="lp-banner lp-banner--warning">
          <span className="lp-banner__glyph" aria-hidden="true">
            !
          </span>
          <div>
            <p className="lp-banner__title">
              {t("recon-differences", { n: recon.findings.length })}
            </p>
            <p>{t("recon-differences-body")}</p>
          </div>
        </div>
      ) : (
        <p className="lp-success">
          <span aria-hidden="true">= </span>
          {t("recon-no-differences")}
        </p>
      )}

      <p className="lp-note" data-testid="recon-counts">
        {counts
          .filter(([, n]) => n > 0)
          .map(([s, n]) => t("recon-count", { status: t(`recon-status-${s}`), n }))
          .join(" · ")}
      </p>

      {RECON_ORDER.map((status) => {
        const group = rows.filter((r) => r.status === status);
        if (group.length === 0) return null;
        const gid = `${headingId}-${status}`;
        return (
          <section key={status} aria-labelledby={gid} className="lp-recon__group">
            <h4 id={gid}>
              <ReconBadge status={status} />{" "}
              <span className="lp-recon__count">{t("recon-group-n", { n: group.length })}</span>
            </h4>
            <p className="lp-prose">{t(`recon-meaning-${status}`, { filter })}</p>
            <ul className="lp-list lp-list--cards">
              {group.map((r) => (
                <li key={`${r.status}-${r.name}`}>
                  <p>
                    <code className="lp-code lp-recon__name">{r.name}</code>
                    {r.listed?.number !== undefined && (
                      <span className="lp-muted"> {t("recon-number", { n: r.listed.number })}</span>
                    )}
                  </p>
                  {r.listed?.note !== undefined && (
                    <p className="lp-note">
                      {t("recon-vendor-note")} <span>{r.listed.note}</span>
                    </p>
                  )}
                  {r.seen.length > 0 && (
                    <p>
                      <span className="lp-muted">
                        {r.status === "out-of-scope"
                          ? t("recon-seen-categories")
                          : t("recon-seen")}{" "}
                      </span>
                      {r.status === "out-of-scope" ? (
                        <span>{r.seen.map((c) => t(`category-${c}`)).join(", ")}</span>
                      ) : (
                        <span lang="en">{r.seen.join("; ")}</span>
                      )}
                    </p>
                  )}
                  {r.candidates.length > 0 && (
                    <details>
                      <summary>{t("recon-candidates", { n: r.candidates.length })}</summary>
                      <ul className="lp-list">
                        {r.candidates.map((c) => (
                          <li key={c} lang="en">
                            {c}
                          </li>
                        ))}
                      </ul>
                    </details>
                  )}
                </li>
              ))}
            </ul>
          </section>
        );
      })}

      {recon.invisible_named.length > 0 && (
        <>
          <h4>{t("recon-invisible-named")}</h4>
          <ul className="lp-list">
            {recon.invisible_named.map((n) => (
              <li key={n}>
                <code className="lp-code">{n}</code>
              </li>
            ))}
          </ul>
        </>
      )}
      {Object.keys(recon.established_unchanged).length > 0 && (
        <>
          <h4>{t("recon-established")}</h4>
          <ul className="lp-list">
            {Object.entries(recon.established_unchanged).map(([sik, src]) => (
              <li key={sik}>
                <code className="lp-code">{sikName(sik)}</code> <span lang="en">{src}</span>
              </li>
            ))}
          </ul>
        </>
      )}
      {recon.notes.length > 0 && (
        <>
          <h4>{t("recon-notes")}</h4>
          <ul className="lp-list">
            {recon.notes.map((n) => (
              <li key={n} lang="en">
                {n}
              </li>
            ))}
          </ul>
        </>
      )}

      <section className="lp-card lp-recon__binding" aria-labelledby={`${headingId}-binding`}>
        <h4 id={`${headingId}-binding`}>{t("recon-binding-heading")}</h4>
        <p className="lp-prose">{t("recon-binding-intro")}</p>
        <dl className="lp-meta lp-meta--stack">
          <div>
            <dt>{t("recon-binding-file")}</dt>
            <dd>
              <code className="lp-code">{vendorPath}</code>
            </dd>
          </div>
          <div>
            <dt>{t("recon-binding-sha256")}</dt>
            <dd>
              {inputs.vendor_compare_sha256 ? (
                <Hash value={inputs.vendor_compare_sha256} />
              ) : (
                t("recon-binding-sha256-older")
              )}
            </dd>
          </div>
          <div>
            <dt>{t("recon-binding-content-hash")}</dt>
            <dd>
              <Hash value={recon.input_hash} />
            </dd>
          </div>
          <div>
            <dt>{t("recon-binding-typed-by")}</dt>
            <dd>
              <code className="lp-code">{inputs.vendor_compare_typed_by ?? ""}</code>
              {typist !== null && ` (${typist.display_name})`}
            </dd>
          </div>
          {reconHash !== undefined && (
            <div>
              <dt>{t("recon-binding-recon-hash")}</dt>
              <dd>
                <Hash value={reconHash} />
              </dd>
            </div>
          )}
        </dl>
      </section>
    </section>
  );
}
