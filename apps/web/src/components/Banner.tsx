import type { ReactNode } from "react";

type Kind = "info" | "warning" | "danger" | "success";

const GLYPH: Record<Kind, string> = { info: "i", warning: "!", danger: "✕", success: "✓" };

/** Inline alert (DESIGN_SYSTEM §6): glyph + text; `role=alert` only for errors. */
export function Banner({
  kind,
  title,
  children,
  live = false,
}: {
  kind: Kind;
  title: string;
  children?: ReactNode;
  live?: boolean;
}) {
  return (
    <div className={`lp-banner lp-banner--${kind}`} role={live ? "alert" : undefined}>
      <span className="lp-banner__glyph" aria-hidden="true">
        {GLYPH[kind]}
      </span>
      <div>
        <p className="lp-banner__title">{title}</p>
        {children}
      </div>
    </div>
  );
}
