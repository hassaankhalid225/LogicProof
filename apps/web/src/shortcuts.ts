// Keyboard shortcuts (ADR-0049, ADR-0052, DESIGN_SYSTEM §8). Single-character keys only act
// when focus is not in a text field, no modal dialog is open and the person has not turned
// them off (WCAG 2.1.4). Every single key can be remapped in Settings (stored in the
// preferences, this browser only). Keys are matched on `KeyboardEvent.key` (the character the
// layout produces), never on `code`, so `?`, `/`, `[` and `]` work on German and other
// layouts where they need Shift, AltGr or Option. No shortcut approves, rejects, releases,
// signs or sends anything: they move focus, open pages and lists, and choose options a person
// still has to save.
import { useEffect, useRef } from "react";
import { href, navigate, type Route } from "./router";

/** Where an action works. Page scopes never overlap each other; `global` overlaps all. */
export type Scope = "global" | "analysis" | "changes" | "trace";
export const SCOPES: readonly Scope[] = ["global", "analysis", "changes", "trace"];

export const ACTION_IDS = [
  "help",
  "search",
  "go",
  "go-dashboard",
  "go-projects",
  "go-settings",
  "go-help",
  "next-item",
  "previous-item",
  "next-finding",
  "previous-finding",
  "next-function",
  "previous-function",
  "review",
  "evidence",
  "comment",
  "choice-1",
  "choice-2",
  "choice-3",
  "next-change",
  "previous-change",
  "diff-layout",
  "trace-toggle",
] as const;
export type ActionId = (typeof ACTION_IDS)[number];

export type ActionDef = {
  id: ActionId;
  /** Default key (one character, lower case for letters). */
  key: string;
  scope: Scope;
  /** Pressed after the "go" key (`g` then `d`). */
  seq?: true;
};

/** Every remappable action with its default key (message ids `kbd-<id>`). */
export const ACTIONS: readonly ActionDef[] = [
  { id: "help", key: "?", scope: "global" },
  { id: "search", key: "/", scope: "global" },
  { id: "go", key: "g", scope: "global" },
  { id: "go-dashboard", key: "d", scope: "global", seq: true },
  { id: "go-projects", key: "p", scope: "global", seq: true },
  { id: "go-settings", key: "s", scope: "global", seq: true },
  { id: "go-help", key: "h", scope: "global", seq: true },
  { id: "next-item", key: "j", scope: "analysis" },
  { id: "previous-item", key: "k", scope: "analysis" },
  { id: "next-finding", key: "n", scope: "analysis" },
  { id: "previous-finding", key: "p", scope: "analysis" },
  { id: "next-function", key: "]", scope: "analysis" },
  { id: "previous-function", key: "[", scope: "analysis" },
  { id: "review", key: "r", scope: "analysis" },
  { id: "evidence", key: "e", scope: "analysis" },
  { id: "comment", key: "c", scope: "analysis" },
  { id: "choice-1", key: "1", scope: "analysis" },
  { id: "choice-2", key: "2", scope: "analysis" },
  { id: "choice-3", key: "3", scope: "analysis" },
  { id: "next-change", key: "n", scope: "changes" },
  { id: "previous-change", key: "p", scope: "changes" },
  { id: "diff-layout", key: "d", scope: "changes" },
  { id: "trace-toggle", key: "x", scope: "trace" },
];

const BY_ID = new Map(ACTIONS.map((a) => [a.id, a]));
export function actionDef(id: ActionId): ActionDef {
  const a = BY_ID.get(id);
  if (a === undefined) throw new Error(`unknown shortcut ${id}`);
  return a;
}

/** Keys that are listed but cannot be remapped (they are not single characters). */
export const FIXED_KEYS: readonly { id: "palette" | "escape"; keys: string[] }[] = [
  { id: "palette", keys: ["Ctrl", "K"] },
  { id: "escape", keys: ["Esc"] },
];

export type KeyMap = Record<ActionId, string>;
export type KeyOverrides = Partial<Record<ActionId, string>>;

/** Letters match in either case (Caps Lock must not break a shortcut); symbols as typed. */
export function normKey(k: string): string {
  return k.toLocaleLowerCase("en");
}

/** A key a person may bind: exactly one visible character (no space, no control). */
export function validKey(k: unknown): k is string {
  if (typeof k !== "string") return false;
  const chars = [...k];
  return chars.length === 1 && !/[\s\p{C}]/u.test(k);
}

/** Two actions compete for a key when both can act on the same page at the same moment. */
export function overlaps(a: ActionDef, b: ActionDef): boolean {
  if ((a.seq ?? false) || (b.seq ?? false)) return (a.seq ?? false) === (b.seq ?? false);
  return a.scope === "global" || b.scope === "global" || a.scope === b.scope;
}

/** The action that already uses `key` where `id` would act, or null. */
export function conflictFor(map: KeyMap, id: ActionId, key: string): ActionId | null {
  const me = actionDef(id);
  const k = normKey(key);
  for (const other of ACTIONS) {
    if (other.id === id) continue;
    if (normKey(map[other.id]) === k && overlaps(me, other)) return other.id;
  }
  return null;
}

export const DEFAULT_KEYS: Readonly<KeyMap> = Object.fromEntries(
  ACTIONS.map((a) => [a.id, a.key]),
) as KeyMap;

/**
 * The keys in effect: defaults with the person's changes. Unknown actions and invalid keys
 * are ignored; while two actions still compete for a key, the change listed later is dropped
 * (the defaults never compete), so a damaged entry can never make a key ambiguous.
 */
export function keyMap(overrides: KeyOverrides | undefined): KeyMap {
  const valid = Object.entries(overrides ?? {}).filter(
    (e): e is [ActionId, string] => BY_ID.has(e[0] as ActionId) && validKey(e[1]),
  );
  let kept = valid.map(([id, k]) => [id, normKey(k)] as const);
  for (;;) {
    const map = { ...DEFAULT_KEYS, ...Object.fromEntries(kept) } as KeyMap;
    const bad = [...kept].reverse().find(([id]) => conflictFor(map, id, map[id]) !== null);
    if (bad === undefined) return map;
    kept = kept.filter(([id]) => id !== bad[0]);
  }
}

/** Only the entries that differ from the defaults (what the preferences store). */
export function overridesOf(map: KeyMap): KeyOverrides {
  const out: KeyOverrides = {};
  for (const a of ACTIONS) if (map[a.id] !== a.key) out[a.id] = map[a.id];
  return out;
}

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

/**
 * The character of a key press a single-key shortcut may use, or null. Modifiers are allowed
 * only when they were needed to type a symbol: AltGr (Windows reports Ctrl + Alt, Linux
 * `AltGraph`) and Option on a Mac produce `[`, `]`, `{` … on German layouts; Shift produces
 * `?` and `/`. Ctrl, Alt or ⌘ with a letter or digit is a browser or system shortcut and
 * never ours. Nothing acts while typing in a field, while composing text (IME) or while a
 * modal dialog is open.
 */
export function shortcutKey(e: KeyboardEvent): string | null {
  if (e.defaultPrevented || e.metaKey || e.isComposing) return null;
  if (isTyping(e.target)) return null;
  if (document.querySelector("dialog[open]") !== null) return null;
  const k = e.key;
  if (!validKey(k)) return null;
  const altGr = e.getModifierState?.("AltGraph") === true;
  if (e.ctrlKey || e.altKey || altGr) {
    if (/[\p{L}\p{N}]/u.test(k)) return null;
    if (e.ctrlKey && !e.altKey && !altGr) return null;
  }
  return normKey(k);
}

/** A plain key press that a single-key shortcut may use. */
export function isShortcutEvent(e: KeyboardEvent): boolean {
  return shortcutKey(e) !== null;
}

/** `Ctrl+K` or `⌘+K` (command palette); not while typing (on a Mac Ctrl+K edits text). */
export function isPaletteEvent(e: KeyboardEvent): boolean {
  if (e.defaultPrevented || e.altKey || e.shiftKey) return false;
  if (!(e.ctrlKey || e.metaKey) || normKey(e.key) !== "k") return false;
  return !isTyping(e.target);
}

/** The key label of a shortcut on this platform (`Ctrl` or `⌘`). */
export function modKeyLabel(): string {
  const p = typeof navigator === "undefined" ? "" : navigator.platform;
  return /Mac|iPhone|iPad/.test(p) ? "⌘" : "Ctrl";
}

/** The keys of an action as shown to the person (`g` then `d` for go-to actions). */
export function shownKeys(map: KeyMap, id: ActionId): string[] {
  return actionDef(id).seq ? [map.go, map[id]] : [map[id]];
}

/** Pressing only a modifier (on the way to `?` or AltGr + `]`) keeps a pending go key. */
const MODIFIER_KEYS = new Set(["Shift", "Control", "Alt", "AltGraph", "Meta", "CapsLock"]);

const GO: Partial<Record<ActionId, Route>> = {
  "go-dashboard": { name: "dashboard" },
  "go-projects": { name: "projects" },
  "go-settings": { name: "settings" },
  "go-help": { name: "help" },
};

/**
 * Moves focus to the next or previous element matching `selector` (cards of safety functions
 * or findings). Starts from the card that holds focus, else from the first or last one.
 */
export function focusItem(step: 1 | -1, selector = "[data-nav-item]"): boolean {
  const items = Array.from(document.querySelectorAll<HTMLElement>(selector));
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

/** The card matching `selector` that holds focus, if any. */
export function currentItem(selector: string): HTMLElement | null {
  const a = document.activeElement;
  if (!(a instanceof Element)) return null;
  return a.closest<HTMLElement>(selector);
}

/** Page actions a page offers to the shortcuts and the command palette. */
export type PageActions = Partial<Record<ActionId, () => boolean | undefined>>;

export type ShortcutOptions = {
  /** Single-key shortcuts on (the person's setting). The palette key works either way. */
  enabled: boolean;
  keys: KeyMap;
  onHelp: () => void;
  onPalette?: (() => void) | undefined;
  /** Actions of the current page (scope-specific), looked up at the moment of the key. */
  pageActions?: (() => PageActions) | undefined;
};

/**
 * The shortcuts of the shell. The go key waits at most 1.5 s for the second key.
 */
export function useGlobalShortcuts(opts: ShortcutOptions): void {
  const pendingG = useRef(0);
  const ref = useRef(opts);
  ref.current = opts;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const o = ref.current;
      if (o.onPalette !== undefined && isPaletteEvent(e)) {
        if (document.querySelector("dialog[open]") !== null) return;
        e.preventDefault();
        o.onPalette();
        return;
      }
      if (!o.enabled) return;
      const k = shortcutKey(e);
      if (k === null) {
        if (!MODIFIER_KEYS.has(e.key)) pendingG.current = 0;
        return;
      }
      const map = o.keys;
      if (pendingG.current > 0 && Date.now() - pendingG.current < 1500) {
        pendingG.current = 0;
        const go = ACTIONS.find((a) => a.seq && map[a.id] === k);
        const to = go === undefined ? undefined : GO[go.id];
        if (to !== undefined) {
          e.preventDefault();
          if (window.location.hash !== href(to)) navigate(to);
        }
        return;
      }
      pendingG.current = 0;
      const action = ACTIONS.find((a) => !a.seq && map[a.id] === k && a.scope === "global");
      if (action !== undefined) {
        if (action.id === "go") {
          pendingG.current = Date.now();
        } else if (action.id === "help") {
          e.preventDefault();
          o.onHelp();
        } else if (action.id === "search") {
          const search = document.querySelector<HTMLElement>('[data-shortcut="search"]');
          if (search !== null) {
            e.preventDefault();
            search.focus();
          }
        }
        return;
      }
      const page = o.pageActions?.() ?? {};
      for (const a of ACTIONS) {
        if (a.seq || a.scope === "global" || map[a.id] !== k) continue;
        const run = page[a.id];
        if (run !== undefined && run() !== false) {
          e.preventDefault();
          return;
        }
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);
}
