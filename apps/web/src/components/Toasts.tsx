import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useT } from "../i18n/useT";

export type ToastKind = "success" | "info" | "danger";

export type ToastInput = {
  kind: ToastKind;
  text: string;
  /** An action next to the text, for example "Undo". */
  action?: { label: string; run: () => void };
};

type Toast = ToastInput & { id: number };

/** How long a success or info message stays when nobody points at it or focuses it. */
export const TOAST_MS = 8000;

const ToastContext = createContext<(t: ToastInput) => void>(() => undefined);

/** `toast({ kind, text, action })` shows a message in the page's message region. */
export function useToast(): (t: ToastInput) => void {
  return useContext(ToastContext);
}

const GLYPH: Record<ToastKind, string> = { success: "✓", info: "i", danger: "✕" };

/**
 * Messages after an action (ADR-0049). Two live regions exist from the start: polite for
 * success and information, assertive for errors. A message never takes focus. Success and
 * information messages leave after {@link TOAST_MS} unless the pointer or focus is on them;
 * errors stay until dismissed. Every message has a dismiss button.
 */
export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const next = useRef(1);
  const push = useCallback((t: ToastInput) => {
    const id = next.current;
    next.current += 1;
    // At most four at once: the oldest goes first.
    setToasts((list) => [...list.slice(-3), { ...t, id }]);
  }, []);
  const dismiss = useCallback((id: number) => {
    setToasts((list) => list.filter((x) => x.id !== id));
  }, []);
  const value = useMemo(() => push, [push]);
  return (
    <ToastContext.Provider value={value}>
      {children}
      <ToastRegion toasts={toasts} dismiss={dismiss} />
    </ToastContext.Provider>
  );
}

function ToastRegion({ toasts, dismiss }: { toasts: Toast[]; dismiss: (id: number) => void }) {
  const t = useT();
  const polite = toasts.filter((x) => x.kind !== "danger");
  const urgent = toasts.filter((x) => x.kind === "danger");
  return (
    <aside className="lp-toasts" aria-label={t("toast-region")}>
      {/* Live regions by attribute, not role: page-level `status` / `alert` roles stay unique
          to the page's own messages (tests and assistive technology find those by role). */}
      <div aria-live="polite" className="lp-toasts__list">
        {polite.map((x) => (
          <ToastItem key={x.id} toast={x} dismiss={dismiss} />
        ))}
      </div>
      <div aria-live="assertive" className="lp-toasts__list">
        {urgent.map((x) => (
          <ToastItem key={x.id} toast={x} dismiss={dismiss} />
        ))}
      </div>
    </aside>
  );
}

function ToastItem({ toast, dismiss }: { toast: Toast; dismiss: (id: number) => void }) {
  const t = useT();
  const [held, setHeld] = useState(false);
  useEffect(() => {
    if (toast.kind === "danger" || held) return;
    const timer = window.setTimeout(() => dismiss(toast.id), TOAST_MS);
    return () => window.clearTimeout(timer);
  }, [toast, held, dismiss]);
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: pointer and focus only pause the timer
    <div
      className={`lp-toast lp-toast--${toast.kind}`}
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
    >
      <span className="lp-toast__glyph" aria-hidden="true">
        {GLYPH[toast.kind]}
      </span>
      <p className="lp-toast__text">{toast.text}</p>
      {toast.action !== undefined && (
        <button
          type="button"
          className="lp-button lp-button--small"
          onClick={() => {
            toast.action?.run();
            dismiss(toast.id);
          }}
        >
          {toast.action.label}
        </button>
      )}
      <button
        type="button"
        className="lp-button lp-button--small lp-button--ghost"
        aria-label={t("toast-dismiss", { text: toast.text })}
        onClick={() => dismiss(toast.id)}
      >
        <span aria-hidden="true">✕</span>
      </button>
    </div>
  );
}
