import type { Status, Verdict } from "../api/types";
import { useT } from "../i18n/useT";

// Glyph + text + colour (+ pattern for unknown): never colour alone (FR-051, WCAG 1.4.1,
// DESIGN_SYSTEM §7.4). Glyphs are decorative; the text carries the meaning.
const VERDICTS: Record<Verdict, { glyph: string; className: string; id: string }> = {
  affected: { glyph: "▲", className: "lp-verdict--affected", id: "verdict-affected" },
  "not affected": { glyph: "○", className: "lp-verdict--not-affected", id: "verdict-not-affected" },
  unknown: {
    glyph: "?",
    className: "lp-verdict--unknown lp-pattern-unknown",
    id: "verdict-unknown",
  },
};

/** Sort order in lists: Unknown → Affected → Not affected (DESIGN_SYSTEM §7.4, D2). */
export const VERDICT_ORDER: Record<Verdict, number> = {
  unknown: 0,
  affected: 1,
  "not affected": 2,
};

export function isVerdict(v: string): v is Verdict {
  return v === "affected" || v === "not affected" || v === "unknown";
}

export function VerdictBadge({ verdict, size = "md" }: { verdict: string; size?: "sm" | "md" }) {
  const t = useT();
  // Anything unexpected is shown as unknown, never as not affected (FR-035, NFR-040).
  const v = isVerdict(verdict) ? VERDICTS[verdict] : VERDICTS.unknown;
  return (
    <span className={`lp-verdict lp-verdict--${size} ${v.className}`}>
      <span aria-hidden="true">{v.glyph}</span>
      <span>{t(v.id)}</span>
    </span>
  );
}

const STATUSES: Record<Status, string> = {
  draft: "✎",
  "in-review": "◔",
  approved: "✓",
  rejected: "✕",
  "needs-analysis": "!",
};

export function StatusBadge({ status }: { status: Status }) {
  const t = useT();
  return (
    <span className={`lp-status lp-status--${status}`}>
      <span aria-hidden="true">{STATUSES[status]}</span>
      <span>{t(`status-${status}`)}</span>
    </span>
  );
}

/** A hash: 12 visible hex digits; the full value for screen readers, copy and tooltip. */
export function Hash({ value }: { value: string }) {
  const short = value.slice(0, 12);
  const rest = value.slice(12);
  return (
    <code className="lp-code lp-hash" title={value}>
      {short}
      {rest !== "" && (
        <>
          <span aria-hidden="true">…</span>
          <span className="lp-visually-hidden">{rest}</span>
        </>
      )}
    </code>
  );
}

/** Counts of verdicts as small badges with numbers (text, not colour). */
export function VerdictCountsView({
  counts,
}: {
  counts: { affected: number; not_affected: number; unknown: number };
}) {
  const t = useT();
  return (
    <span className="lp-counts">
      {counts.unknown > 0 && (
        <span className="lp-count lp-count--unknown">
          <span aria-hidden="true">?</span> {t("count-unknown", { n: counts.unknown })}
        </span>
      )}
      <span className="lp-count lp-count--affected">
        <span aria-hidden="true">▲</span> {t("count-affected", { n: counts.affected })}
      </span>
      <span className="lp-count lp-count--not-affected">
        <span aria-hidden="true">○</span> {t("count-not-affected", { n: counts.not_affected })}
      </span>
    </span>
  );
}
