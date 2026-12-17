// Actions of the current page for the command palette and the page shortcuts (ADR-0052).
// A page registers its list while it is shown; the shell reads it when a key is pressed or
// the palette opens. Commands only move focus, open views or choose options; none of them
// sends, approves, signs or releases anything.
import { useEffect } from "react";
import type { ActionId, PageActions } from "./shortcuts";

export type Command = {
  /** Stable id (also the option id in the palette). */
  id: string;
  /** What the palette shows and searches. */
  label: string;
  /** More words the palette search matches (not shown). */
  keywords?: string | undefined;
  /** The shortcut that runs the same thing (shown next to the label). */
  action?: ActionId | undefined;
  /** Runs the command; `false` means nothing was there to act on. */
  run: () => boolean | undefined;
};

let current: readonly Command[] = [];

/** The commands of the page on screen. */
export function pageCommands(): readonly Command[] {
  return current;
}

/** The page's commands that have a shortcut, keyed by action. */
export function pageActions(): PageActions {
  const out: PageActions = {};
  for (const c of current) if (c.action !== undefined) out[c.action] = c.run;
  return out;
}

/** Registers the page's commands while it is mounted (pass a memoised list). */
export function usePageCommands(cmds: readonly Command[]): void {
  useEffect(() => {
    current = cmds;
    return () => {
      if (current === cmds) current = [];
    };
  }, [cmds]);
}

/** Lower case without accents, so "anderung" finds "Änderung". */
export function fold(s: string): string {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLocaleLowerCase();
}

/** Commands whose label or keywords contain every word of the query, in the given order. */
export function matchCommands<T extends { label: string; keywords?: string | undefined }>(
  list: readonly T[],
  query: string,
): T[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return [...list];
  return list.filter((c) => {
    const hay = fold(`${c.label} ${c.keywords ?? ""}`);
    return words.every((w) => hay.includes(w));
  });
}
