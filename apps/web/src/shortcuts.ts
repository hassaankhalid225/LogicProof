// Keyboard shortcuts (ADR-0049, DESIGN_SYSTEM §8). Single-character keys only act when focus
// is not in a text field and when the person has not turned them off (WCAG 2.1.4). No
// shortcut approves, rejects, releases, signs or sends anything.
import { useEffect, useRef } from "react";
import { href, navigate, type Route } from "./router";

export type ShortcutHelp = {
  keys: string[];
  /** Another key that does the same (for keyboards where the first needs AltGr). */
  alt?: string[];
  id: string;
  scope: "global" | "analysis" | "trace";
};

/** The list the help dialog shows (message ids `kbd-<id>`). */
export const SHORTCUTS: readonly ShortcutHelp[] = [
  { keys: ["?"], id: "help", scope: "global" },
  { keys: ["/"], id: "search", scope: "global" },
  { keys: ["g", "d"], id: "go-dashboard", scope: "global" },
  { keys: ["g", "p"], id: "go-projects", scope: "global" },
  { keys: ["g", "s"], id: "go-settings", scope: "global" },
  { keys: ["g", "h"], id: "go-help", scope: "global" },
  { keys: ["Esc"], id: "escape", scope: "global" },
  { keys: ["j"], alt: ["]"], id: "next-item", scope: "analysis" },
  { keys: ["k"], alt: ["["], id: "previous-item", scope: "analysis" },
  { keys: ["r"], id: "review", scope: "analysis" },
  { keys: ["x"], id: "trace-toggle", scope: "trace" },
];

/** Focus is in a field where keys are text. */
export function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  const tag = target.tagName;
  if (tag === "TEXTAREA" || tag === "SELECT") return true;
  if (tag !== "INPUT") return false;
  const type = (target as HTMLInputElement).type;
  return !["checkbox", "radio", "button", "submit", "reset", "file", "range", "color"].includes(
    type,
  );
}

/** A plain key press that a single-key shortcut may use. */
export function isShortcutEvent(e: KeyboardEvent): boolean {
  if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return false;
  if (isTyping(e.target)) return false;
  // A modal dialog is open: its own keys only.
  if (document.querySelector("dialog[open]") !== null) return false;
  return true;
}

const GO: Record<string, Route> = {
  d: { name: "dashboard" },
  p: { name: "projects" },
  s: { name: "settings" },
  h: { name: "help" },
};

/** Moves focus to the next or previous card (safety function or finding) on the page. */
export function focusItem(step: 1 | -1): boolean {
  const items = Array.from(document.querySelectorAll<HTMLElement>("[data-nav-item]"));
  if (items.length === 0) return false;
  const now = items.findIndex(
    (el) => el === document.activeElement || el.contains(document.activeElement),
  );
  const next =
    items[
      now === -1 ? (step === 1 ? 0 : items.length - 1) : (now + step + items.length) % items.length
    ];
  next?.scrollIntoView?.({ block: "start" });
  next?.focus();
  return next !== undefined;
}

/**
 * The global shortcuts. `enabled` is the person's setting; `onHelp` opens the shortcut list.
 * The "g then letter" sequences wait at most 1.5 s for the second key.
 */
export function useGlobalShortcuts(enabled: boolean, onHelp: () => void): void {
  const pendingG = useRef(0);
  useEffect(() => {
    if (!enabled) return;
    const onKey = (e: KeyboardEvent) => {
      if (!isShortcutEvent(e)) return;
      const k = e.key;
      if (pendingG.current > 0 && Date.now() - pendingG.current < 1500) {
        pendingG.current = 0;
        const to = GO[k.toLowerCase()];
        if (to !== undefined) {
          e.preventDefault();
          if (window.location.hash !== href(to)) navigate(to);
        }
        return;
      }
      pendingG.current = 0;
      if (k === "?") {
        e.preventDefault();
        onHelp();
      } else if (k === "/") {
        const search = document.querySelector<HTMLElement>('[data-shortcut="search"]');
        if (search !== null) {
          e.preventDefault();
          search.focus();
        }
      } else if (k === "g") {
        pendingG.current = Date.now();
      } else if (k === "]" || k === "[" || k === "j" || k === "k") {
        if (focusItem(k === "]" || k === "j" ? 1 : -1)) e.preventDefault();
      } else if (k === "r") {
        const review = document.querySelector<HTMLElement>('[data-shortcut="review"]');
        if (review !== null) {
          e.preventDefault();
          review.scrollIntoView?.({ block: "start" });
          review.focus();
        }
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [enabled, onHelp]);
}
