import type { ReactNode } from "react";

type Kind = "info" | "warning" | "danger" | "success";

const GLYPH: Record<Kind, string> = { info: "i", warning: "!", danger: "✕", success: "✓" };

/** Inline alert (DESIGN_SYSTEM §6): glyph + text; `role=alert` only for errors. */
export function Banner({
  kind,
  title,
  children,
  live = false,
  id,
}: {
  kind: Kind;
  title: string;
  children?: ReactNode;
  live?: boolean;
  /** Lets a form field point at the error with `aria-describedby` (3.3.1). */
  id?: string;
}) {
  return (
    <div id={id} className={`lp-banner lp-banner--${kind}`} role={live ? "alert" : undefined}>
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
