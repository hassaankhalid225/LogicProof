import { type KeyboardEvent, useCallback, useEffect, useId, useRef, useState } from "react";
import { api } from "../api/client";
import type { NotificationList } from "../api/types";
import { useT } from "../i18n/useT";
import { href } from "../router";
import { Time } from "./Time";

/**
 * In-app notifications (FR-056: a mention in a comment on a finding; no e-mail). A
 * disclosure button with the unread count and a panel of the newest notifications. Loads on
 * every route change; a server without notifications shows nothing.
 */
export function Notifications({ routeKey }: { routeKey: string }) {
  const t = useT();
  const id = useId();
  const [list, setList] = useState<NotificationList | null>(null);
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);

  const load = useCallback(() => {
    api
      .notifications()
      .then(setList)
      .catch(() => setList(null));
  }, []);

  // biome-ignore lint/correctness/useExhaustiveDependencies: reload on route changes
  useEffect(load, [load, routeKey]);

  function close() {
    setOpen(false);
    button.current?.focus();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
    }
  }

  function markRead(ids: number[] | "all") {
    api
      .markNotificationsRead(ids === "all" ? { all: true } : { ids })
      .then(setList)
      .catch(() => undefined);
  }

  if (list === null) return null;
  const label = list.unread > 0 ? t("ntf-button-unread", { n: list.unread }) : t("ntf-button");
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: Escape closes the disclosure panel
    <div className="lp-notifications" onKeyDown={onKey}>
      <button
        ref={button}
        type="button"
        className="lp-button"
        aria-expanded={open}
        aria-controls={`${id}-panel`}
        onClick={() => (open ? close() : setOpen(true))}
      >
        {label}
      </button>
      {open && (
        <section
          id={`${id}-panel`}
          className="lp-notifications__panel"
          aria-labelledby={`${id}-title`}
        >
          <h2 id={`${id}-title`} className="lp-banner__title">
            {t("ntf-heading")}
          </h2>
          {list.items.length === 0 ? (
            <p className="lp-note">{t("ntf-none")}</p>
          ) : (
            <ul>
              {list.items.map((n) => (
                <li key={n.id} className="lp-notifications__item">
                  <p>
                    {!n.read && (
                      <>
                        <span aria-hidden="true">● </span>
                        <span className="lp-visually-hidden">{t("ntf-unread-item")}: </span>
                      </>
                    )}
                    {t("ntf-mention", { name: n.by.display_name, analysis: n.analysis_id })}
                  </p>
                  <p className="lp-note">
                    <Time value={n.at} />
                  </p>
                  {/* Plain text excerpt of the comment, rendered as text. */}
                  <p className="lp-comment">{n.excerpt}</p>
                  <p>
                    <a
                      href={href({ name: "analysis", pid: n.project_id, aid: n.analysis_id })}
                      onClick={(e) => {
                        setOpen(false);
                        if (n.read) return;
                        // Mark it read first, so the count reloaded on the next page is current.
                        e.preventDefault();
                        const target = e.currentTarget.getAttribute("href") ?? "";
                        api
                          .markNotificationsRead({ ids: [n.id] })
                          .then(setList)
                          .catch(() => undefined)
                          .finally(() => {
                            window.location.hash = target;
                          });
                      }}
                    >
                      {t("ntf-open", { analysis: n.analysis_id })}
                    </a>
                  </p>
                </li>
              ))}
            </ul>
          )}
          <p className="lp-button-row">
            {list.unread > 0 && (
              <button type="button" className="lp-button" onClick={() => markRead("all")}>
                {t("ntf-mark-all")}
              </button>
            )}
            <button type="button" className="lp-button" onClick={close}>
              {t("ntf-close")}
            </button>
          </p>
        </section>
      )}
    </div>
  );
}
