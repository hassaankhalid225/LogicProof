import { useEffect, useId, useRef } from "react";
import { useT } from "../i18n/useT";
import { usePrefs } from "../prefs";
import { SHORTCUTS } from "../shortcuts";

function Keys({ keys }: { keys: string[] }) {
  return (
    <>
      {keys.map((k, i) => (
        <span key={k}>
          {i > 0 && " "}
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
export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  const t = useT();
  const id = useId();
  const { prefs, update } = usePrefs();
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

  const scopes = ["global", "analysis", "trace"] as const;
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
      {scopes.map((s) => (
        <table key={s} className="lp-table lp-kbd-table">
          <caption>{t(`kbd-scope-${s}`)}</caption>
          <thead>
            <tr>
              <th scope="col">{t("kbd-col-keys")}</th>
              <th scope="col">{t("kbd-col-action")}</th>
            </tr>
          </thead>
          <tbody>
            {SHORTCUTS.filter((x) => x.scope === s).map((x) => (
              <tr key={x.id}>
                <th scope="row">
                  <Keys keys={x.keys} />
                  {x.alt !== undefined && (
                    <>
                      {` ${t("kbd-or")} `}
                      <Keys keys={x.alt} />
                    </>
                  )}
                </th>
                <td>{t(`kbd-${x.id}`)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ))}
      <p className="lp-note">{t("kbd-never")}</p>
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
        <button ref={closeRef} type="button" className="lp-button" onClick={close}>
          {t("kbd-close")}
        </button>
      </p>
    </dialog>
  );
}
