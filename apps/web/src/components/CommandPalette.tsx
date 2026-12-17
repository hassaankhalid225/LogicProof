import { useEffect, useId, useMemo, useRef, useState } from "react";
import { type Command, matchCommands } from "../commands";
import { useT } from "../i18n/useT";
import { usePrefs } from "../prefs";
import { keyMap, shownKeys } from "../shortcuts";

export type PaletteGroup = { id: string; label: string; items: readonly Command[] };

/**
 * Command palette (`Ctrl+K` / `⌘+K`, ADR-0052): a searchable list of pages and of the actions
 * of the current page. ARIA combobox with a listbox (WAI-ARIA APG "combobox with listbox
 * popup"): focus stays in the search field, the arrow keys move the active option
 * (`aria-activedescendant`), Enter runs it, Escape closes and gives focus back. The number of
 * results is announced politely. Choosing runs at once; no command sends or signs anything.
 */
export function CommandPalette({
  groups,
  onClose,
}: {
  groups: readonly PaletteGroup[];
  onClose: () => void;
}) {
  const t = useT();
  const id = useId();
  const { prefs } = usePrefs();
  const keys = useMemo(() => keyMap(prefs.keys), [prefs.keys]);
  const ref = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const opener = useRef<Element | null>(null);
  const restore = useRef(true);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);

  const shown = useMemo(
    () =>
      groups
        .map((g) => ({ ...g, items: matchCommands(g.items, query) }))
        .filter((g) => g.items.length > 0),
    [groups, query],
  );
  const flat = shown.flatMap((g) => g.items);
  const current = flat[Math.min(active, flat.length - 1)];
  const optionId = (c: Command) => `${id}-opt-${c.id}`;

  useEffect(() => {
    opener.current = document.activeElement;
    const d = ref.current;
    if (d !== null) {
      if (typeof d.showModal === "function") d.showModal();
      else d.setAttribute("open", "");
    }
    input.current?.focus();
    return () => {
      const back = opener.current;
      if (restore.current && back instanceof HTMLElement && back.isConnected) back.focus();
    };
  }, []);

  // Keep the active option in view while moving with the arrow keys.
  useEffect(() => {
    if (current === undefined) return;
    document.getElementById(optionId(current))?.scrollIntoView?.({ block: "nearest" });
  });

  function close() {
    const d = ref.current;
    if (d !== null && typeof d.close === "function" && d.open) d.close();
    onClose();
  }

  function choose(c: Command) {
    const d = ref.current;
    if (d !== null && typeof d.close === "function" && d.open) d.close();
    // Focus goes back first; a command that moves focus (next finding, a page) then wins.
    restore.current = false;
    const back = opener.current;
    if (back instanceof HTMLElement && back.isConnected) back.focus();
    onClose();
    c.run();
  }

  function onKeyDown(e: React.KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (flat.length === 0) return;
      const step = e.key === "ArrowDown" ? 1 : -1;
      setActive((a) => (Math.min(a, flat.length - 1) + step + flat.length) % flat.length);
    } else if (e.key === "PageDown" || e.key === "PageUp") {
      e.preventDefault();
      if (flat.length === 0) return;
      setActive((a) =>
        e.key === "PageDown" ? Math.min(flat.length - 1, a + 5) : Math.max(0, a - 5),
      );
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (current !== undefined) choose(current);
    } else if (e.key === "Escape") {
      e.preventDefault();
      close();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      close();
    }
  }

  const listId = `${id}-list`;
  return (
    <dialog
      ref={ref}
      className="lp-dialog lp-palette"
      aria-labelledby={`${id}-title`}
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
    >
      <h2 id={`${id}-title`} className="lp-dialog__title">
        {t("palette-heading")}
      </h2>
      <div className="lp-field">
        <label htmlFor={`${id}-q`}>{t("palette-search")}</label>
        <input
          ref={input}
          id={`${id}-q`}
          className="lp-input"
          type="text"
          role="combobox"
          aria-expanded="true"
          aria-controls={listId}
          aria-autocomplete="list"
          aria-activedescendant={current === undefined ? undefined : optionId(current)}
          aria-describedby={`${id}-help`}
          autoComplete="off"
          spellCheck={false}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setActive(0);
          }}
          onKeyDown={onKeyDown}
        />
        <p id={`${id}-help`} className="lp-note">
          {t("palette-help")}
        </p>
      </div>
      <p className="lp-visually-hidden" aria-live="polite">
        {t("palette-count", { n: flat.length })}
      </p>
      {flat.length === 0 && (
        <p className="lp-empty lp-palette__empty">{t("palette-none", { q: query.trim() })}</p>
      )}
      <div
        id={listId}
        role="listbox"
        aria-label={t("palette-results")}
        className="lp-palette__list"
      >
        {shown.map((g) => (
          // biome-ignore lint/a11y/useSemanticElements: an option group of the listbox (APG), not form controls
          <div key={g.id} role="group" aria-labelledby={`${id}-g-${g.id}`}>
            <p id={`${id}-g-${g.id}`} className="lp-palette__group" role="presentation">
              {g.label}
            </p>
            {g.items.map((c) => {
              const selected = c === current;
              const k = c.action !== undefined && prefs.shortcuts ? shownKeys(keys, c.action) : [];
              return (
                // The option is chosen with the pointer here; the keyboard uses the search field
                // (aria-activedescendant), so the option itself takes no focus.
                // biome-ignore lint/a11y/useKeyWithClickEvents: keyboard handled by the combobox
                // biome-ignore lint/a11y/useFocusableInteractive: focus stays in the combobox (aria-activedescendant)
                <div
                  key={c.id}
                  id={optionId(c)}
                  role="option"
                  aria-selected={selected}
                  className="lp-palette__option"
                  data-active={selected || undefined}
                  onClick={() => choose(c)}
                  onPointerMove={() => {
                    const i = flat.indexOf(c);
                    if (i !== active) setActive(i);
                  }}
                >
                  <span>{c.label}</span>
                  {k.length > 0 && (
                    <span className="lp-palette__keys" aria-hidden="true">
                      {k.map((x) => (
                        <kbd key={x} className="lp-kbd">
                          {x}
                        </kbd>
                      ))}
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        ))}
      </div>
      <p className="lp-dialog__actions">
        <button type="button" className="lp-button" onClick={close}>
          {t("kbd-close")}
        </button>
      </p>
    </dialog>
  );
}
