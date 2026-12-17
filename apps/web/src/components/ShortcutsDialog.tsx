import { useEffect, useId, useMemo, useRef } from "react";
import { useT } from "../i18n/useT";
import { usePrefs } from "../prefs";
import { href } from "../router";
import {
  ACTIONS,
  type ActionId,
  FIXED_KEYS,
  keyMap,
  modKeyLabel,
  SCOPES,
  shownKeys,
} from "../shortcuts";

/** Keys pressed one after the other (`g` `d`) or together (`Ctrl` + `K`). */
export function Keys({ keys, together = false }: { keys: string[]; together?: boolean }) {
  return (
    <>
      {keys.map((k, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: the same key can appear twice
        <span key={i}>
          {i > 0 && (together ? " + " : " ")}
          <kbd className="lp-kbd">{k}</kbd>
        </span>
      ))}
    </>
  );
}

/**
 * The list of keyboard shortcuts (`?`, or the "Keyboard shortcuts" button). Modal, closes with
 * Escape or the close button and gives focus back. It also holds the switch for single-key
 * shortcuts (WCAG 2.1.4), which is in Settings too.
 */
export function ShortcutsDialog({
  onClose,
  onPalette,
}: {
  onClose: () => void;
  /** Opens the command palette instead (signed in only). */
  onPalette?: (() => void) | undefined;
}) {
  const t = useT();
  const id = useId();
  const { prefs, update } = usePrefs();
  const map = useMemo(() => keyMap(prefs.keys), [prefs.keys]);
  const ref = useRef<HTMLDialogElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const opener = useRef<Element | null>(null);

  useEffect(() => {
    opener.current = document.activeElement;
    const d = ref.current;
    if (d !== null) {
      if (typeof d.showModal === "function") d.showModal();
      else d.setAttribute("open", "");
    }
    closeRef.current?.focus();
    return () => {
      const back = opener.current;
      if (back instanceof HTMLElement && back.isConnected) back.focus();
    };
  }, []);

  function close() {
    const d = ref.current;
    if (d !== null && typeof d.close === "function" && d.open) d.close();
    onClose();
  }

  type Row = { id: string; keys: string[]; together?: boolean };
  const rows = (s: (typeof SCOPES)[number]): Row[] => [
    ...(s === "global"
      ? FIXED_KEYS.map((f) => ({
          id: f.id,
          keys: f.id === "palette" ? [modKeyLabel(), "K"] : f.keys,
          together: f.id === "palette",
        }))
      : []),
    ...ACTIONS.filter((a) => a.scope === s && a.id !== "go").map((a) => ({
      id: a.id,
      keys: shownKeys(map, a.id as ActionId),
    })),
  ];
  return (
    <dialog
      ref={ref}
      className="lp-dialog lp-dialog--wide"
      aria-labelledby={`${id}-title`}
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          close();
        }
      }}
    >
      <h2 id={`${id}-title`} className="lp-dialog__title">
        {t("kbd-heading")}
      </h2>
      <p className="lp-note">{t("kbd-intro")}</p>
      {!prefs.shortcuts && <p className="lp-prose">{t("kbd-off-note")}</p>}
      {SCOPES.map((s) => (
        <table key={s} className="lp-table lp-kbd-table">
          <caption>{t(`kbd-scope-${s}`)}</caption>
          <thead>
            <tr>
              <th scope="col">{t("kbd-col-keys")}</th>
              <th scope="col">{t("kbd-col-action")}</th>
            </tr>
          </thead>
          <tbody>
            {rows(s).map((x) => (
              <tr key={x.id}>
                <th scope="row">
                  <Keys keys={x.keys} together={x.together ?? false} />
                </th>
                <td>{t(`kbd-${x.id}`)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ))}
      <p className="lp-note">{t("kbd-never")}</p>
      <p className="lp-note">
        {t("kbd-layout-note")}{" "}
        <a href={href({ name: "settings" })} onClick={() => close()}>
          {t("kbd-change-keys")}
        </a>
      </p>
      <div className="lp-check">
        <input
          id={`${id}-on`}
          type="checkbox"
          checked={prefs.shortcuts}
          onChange={(e) => update({ shortcuts: e.target.checked })}
        />
        <label htmlFor={`${id}-on`}>{t("settings-shortcuts-on")}</label>
      </div>
      <p className="lp-dialog__actions">
        {onPalette !== undefined && (
          <button
            type="button"
            className="lp-button"
            onClick={() => {
              const d = ref.current;
              if (d !== null && typeof d.close === "function" && d.open) d.close();
              onPalette();
            }}
          >
            {t("palette-open")}
          </button>
        )}
        <button ref={closeRef} type="button" className="lp-button" onClick={close}>
          {t("kbd-close")}
        </button>
      </p>
    </dialog>
  );
}
