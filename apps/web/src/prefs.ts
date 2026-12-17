// Per-user display preferences (ADR-0049). Stored in this browser's localStorage only: no
// server API, no telemetry. Every value is validated on load; anything unknown falls back to
// the default, so a damaged or older entry never breaks the app.
import { createContext, useContext } from "react";
import { type KeyOverrides, keyMap, overridesOf } from "./shortcuts";

export type LocalePref = "auto" | "en" | "de";
export type ThemePref = "system" | "light" | "dark";
export type Density = "comfortable" | "compact";
export type MotionPref = "system" | "reduce";
export type TimeDisplay = "utc" | "local";
export type StartPage = "dashboard" | "projects";
/** Rendered changes: old and new side by side on wide screens, or one above the other. */
export type DiffLayout = "auto" | "side" | "stacked";
export const ROW_CHOICES = [10, 25, 50, 100] as const;
export type RowsPerPage = (typeof ROW_CHOICES)[number];

export interface Prefs {
  locale: LocalePref;
  theme: ThemePref;
  density: Density;
  motion: MotionPref;
  time: TimeDisplay;
  start: StartPage;
  rows: RowsPerPage;
  diff: DiffLayout;
  /** Single-character keyboard shortcuts (WCAG 2.1.4: they can be turned off). */
  shortcuts: boolean;
  /** Remapped single keys (ADR-0052): only the changed ones; conflicts are dropped on load. */
  keys: KeyOverrides;
}

export const DEFAULT_PREFS: Readonly<Prefs> = {
  locale: "auto",
  theme: "system",
  density: "comfortable",
  motion: "system",
  time: "utc",
  start: "dashboard",
  rows: 25,
  diff: "auto",
  shortcuts: true,
  keys: {},
};

/** The allowed values of every preference (also used to build the settings form). */
export const CHOICES = {
  locale: ["auto", "en", "de"],
  theme: ["system", "light", "dark"],
  density: ["comfortable", "compact"],
  motion: ["system", "reduce"],
  time: ["utc", "local"],
  start: ["dashboard", "projects"],
  diff: ["auto", "side", "stacked"],
} as const;

export const PREFS_KEY = "logicproof.prefs/1";

function pick<T extends string>(value: unknown, allowed: readonly T[], fallback: T): T {
  return typeof value === "string" && (allowed as readonly string[]).includes(value)
    ? (value as T)
    : fallback;
}

/** Validates a stored value; unknown or missing fields take their default. */
export function parsePrefs(raw: unknown): Prefs {
  const o = typeof raw === "object" && raw !== null ? (raw as Record<string, unknown>) : {};
  const rows = ROW_CHOICES.find((n) => n === o.rows) ?? DEFAULT_PREFS.rows;
  return {
    locale: pick(o.locale, CHOICES.locale, DEFAULT_PREFS.locale),
    theme: pick(o.theme, CHOICES.theme, DEFAULT_PREFS.theme),
    density: pick(o.density, CHOICES.density, DEFAULT_PREFS.density),
    motion: pick(o.motion, CHOICES.motion, DEFAULT_PREFS.motion),
    time: pick(o.time, CHOICES.time, DEFAULT_PREFS.time),
    start: pick(o.start, CHOICES.start, DEFAULT_PREFS.start),
    rows,
    diff: pick(o.diff, CHOICES.diff, DEFAULT_PREFS.diff),
    shortcuts: typeof o.shortcuts === "boolean" ? o.shortcuts : DEFAULT_PREFS.shortcuts,
    keys:
      typeof o.keys === "object" && o.keys !== null && !Array.isArray(o.keys)
        ? overridesOf(keyMap(o.keys as KeyOverrides))
        : {},
  };
}

function storage(): Storage | null {
  try {
    return typeof window === "undefined" ? null : window.localStorage;
  } catch {
    // Storage can be switched off by the browser or by policy: then nothing is kept.
    return null;
  }
}

export function loadPrefs(): Prefs {
  const s = storage();
  if (s === null) return { ...DEFAULT_PREFS };
  try {
    const text = s.getItem(PREFS_KEY);
    return text === null ? { ...DEFAULT_PREFS } : parsePrefs(JSON.parse(text));
  } catch {
    return { ...DEFAULT_PREFS };
  }
}

/** Saves the preferences; `false` when the browser does not keep them (private mode, policy). */
export function savePrefs(p: Prefs): boolean {
  const s = storage();
  if (s === null) return false;
  try {
    s.setItem(PREFS_KEY, JSON.stringify(p));
    return true;
  } catch {
    return false;
  }
}

/** Puts density and motion on `<html>`; CSS reads them (theme is set by the shell). */
export function applyPrefs(p: Prefs): void {
  const root = document.documentElement;
  root.dataset.density = p.density;
  if (p.motion === "reduce") root.dataset.motion = "reduce";
  else delete root.dataset.motion;
}

export type PrefsContextValue = {
  prefs: Prefs;
  /** Changes some preferences and saves them at once. */
  update: (patch: Partial<Prefs>) => void;
  /** Replaces all preferences (reset to defaults, undo). */
  replace: (p: Prefs) => void;
  /** The browser keeps the preferences (localStorage works). */
  persistent: boolean;
  /** The UI language in effect ("auto" resolved). */
  locale: "en" | "de";
};

export const PrefsContext = createContext<PrefsContextValue>({
  prefs: DEFAULT_PREFS,
  update: () => undefined,
  replace: () => undefined,
  persistent: false,
  locale: "en",
});

export function usePrefs(): PrefsContextValue {
  return useContext(PrefsContext);
}
