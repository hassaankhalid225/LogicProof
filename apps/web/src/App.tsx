import { LocalizationProvider } from "@fluent/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, lastActivity, setCsrfToken, UNAUTHORIZED_EVENT } from "./api/client";
import type { AuthMethod, SessionInfo, UserInfo } from "./api/types";
import { type Command, pageActions, pageCommands } from "./commands";
import { Banner } from "./components/Banner";
import { CommandPalette, type PaletteGroup } from "./components/CommandPalette";
import { ConfirmProvider } from "./components/ConfirmDialog";
import { Notifications } from "./components/Notifications";
import { ShortcutsDialog } from "./components/ShortcutsDialog";
import { ToastProvider } from "./components/Toasts";
import { clearAllDrafts, DraftOwnerContext } from "./drafts";
import { createLocalization, type Locale, SUPPORTED_LOCALES } from "./i18n";
import { useErrorText, useT } from "./i18n/useT";
import { AccountPage } from "./pages/AccountPage";
import { AdminUsersPage } from "./pages/AdminUsersPage";
import { AnalysisPage } from "./pages/AnalysisPage";
import { ChangesPage } from "./pages/ChangesPage";
import { DashboardPage } from "./pages/DashboardPage";
import { HelpPage } from "./pages/HelpPage";
import { LoginPage } from "./pages/LoginPage";
import { ProjectPage } from "./pages/ProjectPage";
import { ProjectsPage } from "./pages/ProjectsPage";
import { ReleasesPage } from "./pages/ReleasesPage";
import { SerialTimelinePage } from "./pages/SerialTimelinePage";
import { SettingsPage } from "./pages/SettingsPage";
import { TracePage } from "./pages/TracePage";
import {
  applyPrefs,
  loadPrefs,
  type Prefs,
  PrefsContext,
  type PrefsContextValue,
  savePrefs,
  usePrefs,
} from "./prefs";
import { href, navigate, parseHash, type Route, useRoute } from "./router";
import { keyMap, modKeyLabel, useGlobalShortcuts } from "./shortcuts";
import { SsoContext, type SsoNotice, type SsoState, takeSsoNotice } from "./sso";

export type Theme = "light" | "dark";

type AppProps = {
  /** The browser's language, used while the language preference is "auto". */
  initialLocale: Locale;
  /** The system colour scheme at start, used while the theme preference is "system". */
  initialTheme: Theme;
};

const THEMES: readonly Theme[] = ["light", "dark"];

/** The system colour scheme, following changes while the page is open. */
function useSystemTheme(initial: Theme): Theme {
  const [system, setSystem] = useState<Theme>(initial);
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const on = () => setSystem(mq.matches ? "dark" : "light");
    mq.addEventListener?.("change", on);
    return () => mq.removeEventListener?.("change", on);
  }, []);
  return system;
}

/**
 * Application shell: preferences (ADR-0049), localisation, theme and the session, then the
 * current page. Preferences live in this browser only (localStorage).
 */
export function App({ initialLocale, initialTheme }: AppProps) {
  const [prefs, setPrefs] = useState<Prefs>(() => loadPrefs());
  const [persistent, setPersistent] = useState(true);
  const system = useSystemTheme(initialTheme);
  const locale: Locale = prefs.locale === "auto" ? initialLocale : prefs.locale;
  const theme: Theme = prefs.theme === "system" ? system : prefs.theme;
  const l10n = useMemo(() => createLocalization(locale), [locale]);

  const replace = useCallback((p: Prefs) => {
    setPrefs(p);
    setPersistent(savePrefs(p));
  }, []);
  const update = useCallback((patch: Partial<Prefs>) => {
    setPrefs((prev) => {
      const next = { ...prev, ...patch };
      setPersistent(savePrefs(next));
      return next;
    });
  }, []);
  const ctx = useMemo<PrefsContextValue>(
    () => ({ prefs, update, replace, persistent, locale }),
    [prefs, update, replace, persistent, locale],
  );

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  useEffect(() => applyPrefs(prefs), [prefs]);

  return (
    <PrefsContext.Provider value={ctx}>
      <LocalizationProvider l10n={l10n}>
        <ToastProvider>
          <ConfirmProvider>
            <Shell
              locale={locale}
              setLocale={(l) => update({ locale: l })}
              theme={theme}
              setTheme={(th) => update({ theme: th })}
              start={prefs.start}
            />
          </ConfirmProvider>
        </ToastProvider>
      </LocalizationProvider>
    </PrefsContext.Provider>
  );
}

type SessionState =
  | { kind: "loading" }
  | { kind: "anonymous"; expired: boolean }
  | {
      kind: "user";
      user: UserInfo;
      idleSecs: number;
      twoAdminRule: boolean;
      authMethod: AuthMethod;
      /** Site policy (server config): unsent texts are deleted on sign-out (ADR-0052). */
      clearDrafts: boolean;
    };

/** Seconds before the idle timeout at which the page warns (WCAG 2.2.1). */
export const IDLE_WARNING_SECS = 120;

function Shell({
  locale,
  setLocale,
  theme,
  setTheme,
  start,
}: {
  locale: Locale;
  setLocale: (l: Locale) => void;
  theme: Theme;
  setTheme: (t: Theme) => void;
  start: Prefs["start"];
}) {
  const t = useT();
  const route = useRoute();
  const { prefs, update } = usePrefs();
  const [menuOpen, setMenuOpen] = useState(false);
  const [keysOpen, setKeysOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const menuButton = useRef<HTMLButtonElement>(null);
  const openKeys = useCallback(() => setKeysOpen(true), []);
  const openPalette = useCallback(() => setPaletteOpen(true), []);
  const keys = useMemo(() => keyMap(prefs.keys), [prefs.keys]);
  const [session, setSession] = useState<SessionState>({ kind: "loading" });
  useGlobalShortcuts({
    enabled: prefs.shortcuts && !keysOpen && !paletteOpen,
    keys,
    onHelp: openKeys,
    onPalette: session.kind === "user" ? openPalette : undefined,
    pageActions,
  });
  // Single sign-on (ADR-0041): the provider's name, and the result of a round trip to it.
  const [provider, setProvider] = useState<string | null>(null);
  const [ssoNotice, setSsoNotice] = useState<SsoNotice | null>(() => takeSsoNotice());

  const accept = useCallback((s: SessionInfo) => {
    setCsrfToken(s.csrf_token);
    setSession({
      kind: "user",
      user: s.user,
      idleSecs: s.idle_timeout_secs,
      twoAdminRule: s.two_admin_rule ?? false,
      authMethod: s.auth_method ?? "password",
      clearDrafts: s.clear_drafts_on_sign_out ?? false,
    });
  }, []);

  useEffect(() => {
    api
      .ssoInfo()
      .then((i) =>
        setProvider(i.enabled ? (i.display_name ?? "").trim() || t("sso-provider-fallback") : null),
      )
      .catch(() => setProvider(null));
  }, [t]);

  const sso = useMemo<SsoState>(
    () => ({
      authMethod: session.kind === "user" ? session.authMethod : "password",
      provider,
    }),
    [session, provider],
  );

  useEffect(() => {
    api
      .session()
      .then(accept)
      // 401: not signed in. Anything else (server down) also shows the login page, which
      // reports the error when the user tries to sign in.
      .catch(() => setSession({ kind: "anonymous", expired: false }));
    const onUnauthorized = () => {
      setCsrfToken("");
      // A 401 while signed in means the session ended: say so on the sign-in page.
      setSession((prev) => ({ kind: "anonymous", expired: prev.kind === "user" }));
    };
    window.addEventListener(UNAUTHORIZED_EVENT, onUnauthorized);
    return () => window.removeEventListener(UNAUTHORIZED_EVENT, onUnauthorized);
  }, [accept]);

  // Per-route title (WCAG 2.4.2); pages with a loaded subject refine it.
  useEffect(() => {
    const titles: Record<Route["name"], string> = {
      dashboard: t("dashboard-heading"),
      projects: t("projects-heading"),
      users: t("users-heading"),
      account: t("account-heading"),
      settings: t("settings-heading"),
      help: t("help-heading"),
      project: t("project-heading-fallback"),
      analysis: t("analysis-title-suffix"),
      changes: t("diff-page-heading"),
      trace: t("trace-link"),
      releases: t("releases-heading"),
      serial: t("releases-current-heading"),
      "not-found": t("not-found-heading"),
    };
    document.title =
      session.kind === "user"
        ? `${titles[route.name]} · LogicProof`
        : `${t("login-heading")} · LogicProof`;
  }, [route, session.kind, t]);

  // The narrow-screen menu closes when a page is chosen.
  // biome-ignore lint/correctness/useExhaustiveDependencies: run on route changes only
  useEffect(() => setMenuOpen(false), [route]);

  // Default start page (ADR-0049): only when the address names no page at all.
  const started = useRef(false);
  useEffect(() => {
    if (session.kind !== "user" || started.current) return;
    started.current = true;
    const bare = window.location.hash.replace(/^#\/?/, "") === "";
    if (bare && start === "projects" && parseHash(window.location.hash).name === "dashboard") {
      window.location.replace(href({ name: "projects" }));
    }
  }, [session.kind, start]);

  // Move focus to the main region after navigation so screen-reader users hear the new page.
  const first = useRef(true);
  // biome-ignore lint/correctness/useExhaustiveDependencies: run on route changes only
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    document.getElementById("main")?.focus();
  }, [route]);

  // Signing in or out replaces the page and removes the control that had focus: move focus to
  // the new main region instead of leaving it on the body (2.4.3). Not on the first load.
  const signedIn = session.kind === "user";
  const previous = useRef<boolean | null>(null);
  useEffect(() => {
    if (session.kind === "loading") return;
    if (previous.current !== null && previous.current !== signedIn) {
      document.getElementById("main")?.focus();
    }
    previous.current = signedIn;
  }, [signedIn, session.kind]);

  async function logout() {
    // Site policy for shared workstations (ADR-0052): unsent texts go with the session.
    if (session.kind === "user" && session.clearDrafts) clearAllDrafts();
    let idpLogout: string | null = null;
    try {
      const r = await api.logout();
      // A single sign-on session: also sign out at the provider (RP-initiated logout).
      if (r !== undefined && /^https?:\/\//.test(r.idp_logout_url)) idpLogout = r.idp_logout_url;
    } catch {
      // Already signed out on the server.
    }
    setCsrfToken("");
    setSession({ kind: "anonymous", expired: false });
    if (idpLogout !== null) window.location.assign(idpLogout);
  }

  return (
    <SsoContext.Provider value={sso}>
      <div className="lp-shell">
        <a className="lp-skip" href="#main">
          {t("skip-to-content")}
        </a>
        <header className="lp-topbar" data-signed-in={session.kind === "user"}>
          <div className="lp-topbar__brand">
            <svg className="lp-logo" viewBox="0 0 32 32" aria-hidden="true" focusable="false">
              <rect x="1" y="1" width="30" height="30" rx="6" className="lp-logo__frame" />
              <path d="M9 8v16h14" className="lp-logo__mark" />
              <path d="M15 17l3 3 6-8" className="lp-logo__tick" />
            </svg>
            <div>
              <h1 className="lp-brand">
                <a href={href({ name: "dashboard" })}>{t("app-name")}</a>
              </h1>
              <p className="lp-tagline">{t("app-tagline")}</p>
            </div>
          </div>
          {session.kind === "user" && (
            <button
              ref={menuButton}
              type="button"
              className="lp-button lp-menu-button"
              aria-expanded={menuOpen}
              aria-controls="lp-menu"
              onClick={() => setMenuOpen((o) => !o)}
            >
              <span aria-hidden="true">{menuOpen ? "✕" : "☰"}</span> {t("nav-menu")}
            </button>
          )}
          {/* biome-ignore lint/a11y/noStaticElementInteractions: Escape closes the narrow-screen menu */}
          <div
            id="lp-menu"
            className="lp-topbar__menu"
            data-open={menuOpen}
            onKeyDown={(e) => {
              if (e.key === "Escape" && menuOpen) {
                setMenuOpen(false);
                menuButton.current?.focus();
              }
            }}
          >
            {session.kind === "user" && <MainNav route={route} user={session.user} />}
            {session.kind === "user" && (
              <button
                type="button"
                className="lp-button lp-button--ghost lp-palette-button"
                aria-keyshortcuts="Control+K Meta+K"
                onClick={openPalette}
              >
                <span aria-hidden="true">⌕</span> {t("palette-open")}{" "}
                <kbd className="lp-kbd">{`${modKeyLabel()} K`}</kbd>
              </button>
            )}
            <div className="lp-controls">
              <fieldset className="lp-segmented">
                <legend className="lp-visually-hidden">{t("nav-language")}</legend>
                {SUPPORTED_LOCALES.map((code) => (
                  <button
                    key={code}
                    type="button"
                    className="lp-button lp-button--seg"
                    lang={code}
                    aria-pressed={code === locale}
                    onClick={() => setLocale(code)}
                  >
                    {code.toUpperCase()}
                  </button>
                ))}
              </fieldset>
              <fieldset className="lp-segmented">
                <legend className="lp-visually-hidden">{t("nav-theme")}</legend>
                {THEMES.map((th) => (
                  <button
                    key={th}
                    type="button"
                    className="lp-button lp-button--seg"
                    aria-pressed={th === theme}
                    onClick={() => setTheme(th)}
                  >
                    {t(`theme-${th}`)}
                  </button>
                ))}
              </fieldset>
              {session.kind === "user" && (
                <div className="lp-user">
                  <span className="lp-user__name">
                    <span className="lp-visually-hidden">{t("signed-in-as")} </span>
                    {session.user.display_name}
                    {session.user.admin && <span className="lp-chip">{t("admin")}</span>}
                  </span>
                  <Notifications routeKey={href(route)} />
                  <a
                    className="lp-button lp-button--ghost"
                    href={href({ name: "settings" })}
                    aria-current={route.name === "settings" ? "page" : undefined}
                  >
                    {t("nav-settings")}
                  </a>
                  <a
                    className="lp-button lp-button--ghost"
                    href={href({ name: "account" })}
                    aria-current={route.name === "account" ? "page" : undefined}
                  >
                    {t("nav-account")}
                  </a>
                  <button
                    type="button"
                    className="lp-button lp-button--ghost"
                    onClick={() => void logout()}
                  >
                    {t("logout")}
                  </button>
                </div>
              )}
            </div>
          </div>
        </header>
        {session.kind === "loading" && (
          <main className="lp-main" id="main" tabIndex={-1} aria-busy="true">
            <h2>{t("loading")}</h2>
          </main>
        )}
        {ssoNotice !== null && (
          <SsoNoticeBanner
            notice={ssoNotice}
            provider={provider}
            onDismiss={() => setSsoNotice(null)}
          />
        )}
        {session.kind === "anonymous" &&
          (route.name === "help" ? (
            <HelpPage onShortcuts={openKeys} signedOut />
          ) : (
            <LoginPage onLogin={accept} expired={session.expired} />
          ))}
        {session.kind === "user" && (
          <DraftOwnerContext.Provider value={session.user.username}>
            <Page
              route={route}
              user={session.user}
              twoAdminRule={session.twoAdminRule}
              clearDrafts={session.clearDrafts}
              onShortcuts={openKeys}
            />
          </DraftOwnerContext.Provider>
        )}
        <footer className="lp-footer">
          <p>{t("home-disclaimer")}</p>
          <ul className="lp-footer__links">
            <li>
              <a href={href({ name: "help" })}>{t("nav-help")}</a>
            </li>
            <li>
              <button type="button" className="lp-linkbutton" onClick={openKeys}>
                {t("kbd-open")}
              </button>
            </li>
            {session.kind === "user" && (
              <li>
                <a href={href({ name: "settings" })}>{t("nav-settings")}</a>
              </li>
            )}
          </ul>
        </footer>
        {session.kind === "user" && <IdleWarning idleSecs={session.idleSecs} />}
        {keysOpen && (
          <ShortcutsDialog
            onClose={() => setKeysOpen(false)}
            onPalette={
              session.kind === "user"
                ? () => {
                    setKeysOpen(false);
                    openPalette();
                  }
                : undefined
            }
          />
        )}
        {paletteOpen && session.kind === "user" && (
          <CommandPalette
            groups={paletteGroups({
              t,
              route,
              admin: session.user.admin,
              shortcutsOn: prefs.shortcuts,
              setLocale,
              setTheme: (th) => update({ theme: th }),
              setShortcuts: (on) => update({ shortcuts: on }),
              openKeys,
            })}
            onClose={() => setPaletteOpen(false)}
          />
        )}
      </div>
    </SsoContext.Provider>
  );
}

/**
 * The command palette's lists (ADR-0052): actions of the page on screen, pages to go to (with
 * the project and analysis of the current address), and display preferences. Nothing here
 * sends anything to the server.
 */
function paletteGroups({
  t,
  route,
  admin,
  shortcutsOn,
  setLocale,
  setTheme,
  setShortcuts,
  openKeys,
}: {
  t: ReturnType<typeof useT>;
  route: Route;
  admin: boolean;
  shortcutsOn: boolean;
  setLocale: (l: Locale) => void;
  setTheme: (th: Prefs["theme"]) => void;
  setShortcuts: (on: boolean) => void;
  openKeys: () => void;
}): PaletteGroup[] {
  const go = (id: string, label: string, to: Route, keywords?: string): Command => ({
    id: `go-${id}`,
    label,
    keywords: `${t("palette-go-words")} ${keywords ?? ""}`,
    action:
      id === "dashboard" || id === "projects" || id === "settings" || id === "help"
        ? (`go-${id}` as const)
        : undefined,
    run: () => {
      if (window.location.hash !== href(to)) navigate(to);
      return true;
    },
  });
  const pages: Command[] = [];
  if ("pid" in route) {
    const pid = route.pid;
    if ("aid" in route && route.name !== "analysis") {
      pages.push(
        go(
          "analysis",
          t("palette-go-analysis", { aid: route.aid }),
          { name: "analysis", pid, aid: route.aid },
          route.aid,
        ),
      );
    }
    if (route.name === "analysis") {
      pages.push(
        go(
          "changes",
          t("palette-go-changes", { aid: route.aid }),
          { name: "changes", pid, aid: route.aid },
          route.aid,
        ),
      );
    }
    if (route.name !== "project") {
      pages.push(go("project", t("palette-go-project", { pid }), { name: "project", pid }, pid));
    }
    if (route.name !== "releases") {
      pages.push(go("releases", t("palette-go-releases", { pid }), { name: "releases", pid }, pid));
    }
  }
  pages.push(
    go("dashboard", t("nav-dashboard"), { name: "dashboard" }),
    go("projects", t("nav-projects"), { name: "projects" }),
    ...(admin ? [go("users", t("nav-users"), { name: "users" })] : []),
    go("settings", t("nav-settings"), { name: "settings" }),
    go("account", t("nav-account"), { name: "account" }),
    go("help", t("nav-help"), { name: "help" }),
  );
  const set = (id: string, label: string, run: () => void, keywords?: string): Command => ({
    id,
    label,
    keywords,
    run: () => {
      run();
      return true;
    },
  });
  const prefsGroup: Command[] = [
    set("kbd", t("palette-shortcuts"), openKeys, t("palette-shortcuts-words")),
    set(
      "single-keys",
      shortcutsOn ? t("palette-keys-off") : t("palette-keys-on"),
      () => setShortcuts(!shortcutsOn),
      t("palette-shortcuts-words"),
    ),
    set(
      "lang-en",
      t("palette-lang", { lang: "English" }),
      () => setLocale("en"),
      "language sprache",
    ),
    set(
      "lang-de",
      t("palette-lang", { lang: "Deutsch" }),
      () => setLocale("de"),
      "language sprache",
    ),
    set("theme-light", t("palette-theme-light"), () => setTheme("light")),
    set("theme-dark", t("palette-theme-dark"), () => setTheme("dark")),
    set("theme-system", t("palette-theme-system"), () => setTheme("system")),
  ];
  return [
    { id: "page", label: t("palette-group-page"), items: pageCommands() },
    { id: "go", label: t("palette-group-go"), items: pages },
    { id: "prefs", label: t("palette-group-prefs"), items: prefsGroup },
  ];
}

/** The outcome of a sign-in, link or re-authentication at the identity provider. */
function SsoNoticeBanner({
  notice,
  provider,
  onDismiss,
}: {
  notice: SsoNotice;
  provider: string | null;
  onDismiss: () => void;
}) {
  const t = useT();
  const errorText = useErrorText();
  const name = provider ?? t("sso-provider-fallback");
  const title =
    notice.kind === "success"
      ? t(notice.code === "linked" ? "sso-notice-linked" : "sso-notice-reauth-ok", {
          provider: name,
        })
      : errorText(notice.code);
  return (
    <div className="lp-main lp-sso-notice" role={notice.kind === "success" ? "status" : undefined}>
      <Banner kind={notice.kind} title={title} live={notice.kind === "danger"}>
        <p>
          <button type="button" className="lp-button" onClick={onDismiss}>
            {t("sso-notice-dismiss")}
          </button>
        </p>
      </Banner>
    </div>
  );
}

/** Main navigation; the link of the current section carries `aria-current="page"`. */
function MainNav({ route, user }: { route: Route; user: UserInfo }) {
  const t = useT();
  const section =
    route.name === "project" ||
    route.name === "analysis" ||
    route.name === "changes" ||
    route.name === "trace" ||
    route.name === "releases" ||
    route.name === "serial"
      ? "projects"
      : (route.name as string);
  const items: { name: "dashboard" | "projects" | "users" | "help"; label: string }[] = [
    { name: "dashboard", label: t("nav-dashboard") },
    { name: "projects", label: t("nav-projects") },
    ...(user.admin ? [{ name: "users" as const, label: t("nav-users") }] : []),
    { name: "help", label: t("nav-help") },
  ];
  return (
    <nav className="lp-nav" aria-label={t("nav-main")}>
      <ul>
        {items.map((i) => (
          <li key={i.name}>
            <a href={href({ name: i.name })} aria-current={section === i.name ? "page" : undefined}>
              {i.label}
            </a>
          </li>
        ))}
      </ul>
    </nav>
  );
}

/**
 * Session idle timeout (WCAG 2.2.1 timing adjustable). The server ends a session after
 * `idle_timeout_secs` without a request. Keyboard or pointer use on the page counts as
 * activity: once half the idle time has passed without a request, the next key press or
 * click renews the session, so typing a long reason does not lose it. Without any activity
 * the page warns two minutes before the end and offers to stay signed in.
 */
export function IdleWarning({ idleSecs }: { idleSecs: number }) {
  const t = useT();
  const [warn, setWarn] = useState(false);
  const renewing = useRef(false);
  const renew = useCallback(() => {
    if (renewing.current) return;
    renewing.current = true;
    api
      .session()
      .then(() => setWarn(false))
      .catch(() => undefined)
      .finally(() => {
        renewing.current = false;
      });
  }, []);
  useEffect(() => {
    const idleMs = idleSecs * 1000;
    const onActive = () => {
      if (Date.now() - lastActivity() > idleMs / 2) renew();
    };
    const tick = () => setWarn(Date.now() - lastActivity() > idleMs - IDLE_WARNING_SECS * 1000);
    window.addEventListener("keydown", onActive);
    window.addEventListener("pointerdown", onActive);
    const timer = window.setInterval(tick, 5000);
    return () => {
      window.removeEventListener("keydown", onActive);
      window.removeEventListener("pointerdown", onActive);
      window.clearInterval(timer);
    };
  }, [idleSecs, renew]);
  if (!warn) return null;
  return (
    <div className="lp-banner lp-banner--warning lp-session-warning" role="alert">
      <span className="lp-banner__glyph" aria-hidden="true">
        !
      </span>
      <div>
        <p className="lp-banner__title">
          {t("session-warning", { minutes: Math.round(IDLE_WARNING_SECS / 60) })}
        </p>
        <p>
          <button type="button" className="lp-button lp-button--primary" onClick={renew}>
            {t("session-stay")}
          </button>
        </p>
      </div>
    </div>
  );
}

function Page({
  route,
  user,
  twoAdminRule,
  clearDrafts,
  onShortcuts,
}: {
  route: Route;
  user: UserInfo;
  twoAdminRule: boolean;
  clearDrafts: boolean;
  onShortcuts: () => void;
}) {
  switch (route.name) {
    case "dashboard":
      return <DashboardPage user={user} />;
    case "projects":
      return <ProjectsPage user={user} />;
    case "users":
      return user.admin ? <AdminUsersPage me={user} twoAdminRule={twoAdminRule} /> : <NotFound />;
    case "account":
      return <AccountPage user={user} />;
    case "settings":
      return <SettingsPage onShortcuts={onShortcuts} clearDraftsOnSignOut={clearDrafts} />;
    case "help":
      return <HelpPage onShortcuts={onShortcuts} />;
    case "project":
      return <ProjectPage key={route.pid} pid={route.pid} user={user} />;
    case "analysis":
      return (
        <AnalysisPage
          key={`${route.pid}/${route.aid}`}
          pid={route.pid}
          aid={route.aid}
          username={user.username}
        />
      );
    case "changes":
      return <ChangesPage key={`${route.pid}/${route.aid}`} pid={route.pid} aid={route.aid} />;
    case "trace":
      return <TracePage key={href(route)} pid={route.pid} aid={route.aid} sf={route.sf} />;
    case "releases":
      return <ReleasesPage key={route.pid} pid={route.pid} />;
    case "serial":
      return (
        <SerialTimelinePage
          key={`${route.pid}/${route.serial}`}
          pid={route.pid}
          serial={route.serial}
        />
      );
    default:
      return <NotFound />;
  }
}

function NotFound() {
  const t = useT();
  return (
    <main className="lp-main" id="main" tabIndex={-1}>
      <h2>{t("not-found-heading")}</h2>
      <p className="lp-prose">{t("not-found-body")}</p>
      <ul className="lp-list">
        <li>
          <a href={href({ name: "dashboard" })}>{t("not-found-dashboard")}</a>
        </li>
        <li>
          <a href={href({ name: "projects" })}>{t("back-to-projects")}</a>
        </li>
      </ul>
    </main>
  );
}
