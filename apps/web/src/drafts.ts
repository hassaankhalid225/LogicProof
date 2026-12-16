// Unsent texts (justifications, reasons, comments) kept on this device so a reload or a lost
// session does not lose them (ADR-0049). localStorage only, per signed-in user, cleared when
// the text is sent, dropped after DRAFT_DAYS. Nothing leaves the browser.
import { createContext, useCallback, useContext, useRef, useState } from "react";

export const DRAFT_PREFIX = "logicproof.draft/1:";
export const DRAFT_DAYS = 30;

/** The signed-in username: drafts of one person are never shown to another. */
export const DraftOwnerContext = createContext<string>("");

type Stored = { text: string; at: number };

function storage(): Storage | null {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

function read(key: string): Stored | null {
  const s = storage();
  if (s === null) return null;
  try {
    const raw = s.getItem(key);
    if (raw === null) return null;
    const v = JSON.parse(raw) as Partial<Stored>;
    if (typeof v.text !== "string" || typeof v.at !== "number") return null;
    if (Date.now() - v.at > DRAFT_DAYS * 86_400_000) {
      s.removeItem(key);
      return null;
    }
    return { text: v.text, at: v.at };
  } catch {
    return null;
  }
}

function write(key: string, text: string): void {
  const s = storage();
  if (s === null) return;
  try {
    if (text.trim() === "") s.removeItem(key);
    else s.setItem(key, JSON.stringify({ text, at: Date.now() }));
  } catch {
    // Quota or policy: the draft is simply not kept.
  }
}

/** Keys of every draft on this device (all users). */
export function draftKeys(): string[] {
  const s = storage();
  if (s === null) return [];
  const out: string[] = [];
  for (let i = 0; i < s.length; i += 1) {
    const k = s.key(i);
    if (k?.startsWith(DRAFT_PREFIX)) out.push(k);
  }
  return out;
}

/** Deletes every draft on this device; returns how many there were. */
export function clearAllDrafts(): number {
  const keys = draftKeys();
  const s = storage();
  for (const k of keys) s?.removeItem(k);
  return keys.length;
}

/** The storage key of one text field. */
export function draftKey(owner: string, parts: readonly string[]): string {
  return `${DRAFT_PREFIX}${[owner, ...parts].map(encodeURIComponent).join(":")}`;
}

export type Draft = {
  value: string;
  set: (text: string) => void;
  /** A saved draft was put back into the field when it opened. */
  restored: boolean;
  /** Forget the draft (after a successful send, or when the person discards it). */
  clear: () => void;
};

/**
 * A text field's value backed by a local draft. `initial` is the value the server holds (for
 * example the justification in force); a stored draft that differs from it is restored.
 * Without a signed-in owner nothing is stored.
 */
export function useDraft(parts: readonly string[], initial = ""): Draft {
  const owner = useContext(DraftOwnerContext);
  const key = owner === "" ? null : draftKey(owner, parts);
  const first = useRef<{ text: string; restored: boolean } | null>(null);
  if (first.current === null) {
    const d = key === null ? null : read(key);
    first.current =
      d !== null && d.text !== initial
        ? { text: d.text, restored: true }
        : { text: initial, restored: false };
  }
  const [value, setValue] = useState(first.current.text);
  const [restored, setRestored] = useState(first.current.restored);

  const set = useCallback(
    (text: string) => {
      setValue(text);
      if (key !== null) {
        if (text === initial) write(key, "");
        else write(key, text);
      }
    },
    [key, initial],
  );
  const clear = useCallback(() => {
    if (key !== null) write(key, "");
    setRestored(false);
  }, [key]);

  return { value, set, restored, clear };
}

/** "At least one sentence" as the server counts it (lp-workflow `is_sentence`). */
export function textStats(text: string): { chars: number; words: number } {
  const t = text.trim();
  return {
    chars: Array.from(t).length,
    words: t.split(/\s+/).filter((w) => /[\p{L}\p{N}]/u.test(w)).length,
  };
}
