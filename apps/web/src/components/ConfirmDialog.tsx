import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useId,
  useRef,
  useState,
} from "react";
import { useT } from "../i18n/useT";

export type ConfirmOptions = {
  /** The question, for example "Approve CA-0002?". */
  title: string;
  /** What happens, in plain words; one paragraph per entry. */
  body: string[];
  /** The confirming button names the action ("Sign and approve"), never just "OK". */
  confirmLabel: string;
  /** Destructive or hard-to-undo actions get the danger style (plus the text). */
  danger?: boolean;
};

type Request = ConfirmOptions & { resolve: (ok: boolean) => void };

const ConfirmContext = createContext<(o: ConfirmOptions) => Promise<boolean>>(() =>
  Promise.resolve(true),
);

/** `await confirm({...})` is `true` only when the person chose the confirming button. */
export function useConfirm(): (o: ConfirmOptions) => Promise<boolean> {
  return useContext(ConfirmContext);
}

/**
 * One modal confirmation dialog for consequential actions (ADR-0049). Native `<dialog>` with
 * `showModal()` (focus stays inside, the page behind is inert); Escape cancels; focus starts
 * on "Cancel" and returns to the control that opened it. Nothing is sent unless the person
 * chooses the confirming button.
 */
export function ConfirmProvider({ children }: { children: ReactNode }) {
  const [req, setReq] = useState<Request | null>(null);
  const confirm = useCallback(
    (o: ConfirmOptions) => new Promise<boolean>((resolve) => setReq({ ...o, resolve })),
    [],
  );
  return (
    <ConfirmContext.Provider value={confirm}>
      {children}
      {req !== null && <ConfirmDialog req={req} onDone={() => setReq(null)} />}
    </ConfirmContext.Provider>
  );
}

function ConfirmDialog({ req, onDone }: { req: Request; onDone: () => void }) {
  const t = useT();
  const id = useId();
  const ref = useRef<HTMLDialogElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const opener = useRef<Element | null>(null);
  const settled = useRef(false);

  const finish = useCallback(
    (ok: boolean) => {
      if (settled.current) return;
      settled.current = true;
      const d = ref.current;
      if (d !== null) {
        if (typeof d.close === "function" && d.open) d.close();
        else d.removeAttribute("open");
      }
      const back = opener.current;
      if (back instanceof HTMLElement && back.isConnected) back.focus();
      req.resolve(ok);
      onDone();
    },
    [req, onDone],
  );

  useEffect(() => {
    opener.current = document.activeElement;
    const d = ref.current;
    if (d === null) return;
    // jsdom has no showModal(): the open attribute gives the same content to tests.
    if (typeof d.showModal === "function") d.showModal();
    else d.setAttribute("open", "");
    cancelRef.current?.focus();
  }, []);

  return (
    <dialog
      ref={ref}
      className="lp-dialog"
      aria-labelledby={`${id}-title`}
      aria-describedby={`${id}-body`}
      onCancel={(e) => {
        // Escape: cancel, and let this component close the dialog and restore focus.
        e.preventDefault();
        finish(false);
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          finish(false);
        }
      }}
    >
      <h2 id={`${id}-title`} className="lp-dialog__title">
        {req.title}
      </h2>
      <div id={`${id}-body`} className="lp-dialog__body">
        {req.body.map((p) => (
          <p key={p}>{p}</p>
        ))}
      </div>
      <p className="lp-dialog__actions">
        <button ref={cancelRef} type="button" className="lp-button" onClick={() => finish(false)}>
          {t("confirm-cancel")}
        </button>
        <button
          type="button"
          className={`lp-button ${req.danger ? "lp-button--danger-solid" : "lp-button--primary"}`}
          onClick={() => finish(true)}
        >
          {req.confirmLabel}
        </button>
      </p>
    </dialog>
  );
}
