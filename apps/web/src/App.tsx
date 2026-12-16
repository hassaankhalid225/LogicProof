import { LocalizationProvider } from "@fluent/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, lastActivity, setCsrfToken, UNAUTHORIZED_EVENT } from "./api/client";
import type { AuthMethod, SessionInfo, UserInfo } from "./api/types";
import { Banner } from "./components/Banner";
import { Notifications } from "./components/Notifications";
import { createLocalization, type Locale, SUPPORTED_LOCALES } from "./i18n";
import { useErrorText, useT } from "./i18n/useT";
import { AccountPage } from "./pages/AccountPage";
import { AdminUsersPage } from "./pages/AdminUsersPage";
import { AnalysisPage } from "./pages/AnalysisPage";
import { ChangesPage } from "./pages/ChangesPage";
import { DashboardPage } from "./pages/DashboardPage";
import { LoginPage } from "./pages/LoginPage";
import { ProjectPage } from "./pages/ProjectPage";
import { ProjectsPage } from "./pages/ProjectsPage";
import { ReleasesPage } from "./pages/ReleasesPage";
import { SerialTimelinePage } from "./pages/SerialTimelinePage";
import { TracePage } from "./pages/TracePage";
import { href, type Route, useRoute } from "./router";
import { SsoContext, type SsoNotice, type SsoState, takeSsoNotice } from "./sso";

export type Theme = "light" | "dark";

type AppProps = {
  initialLocale: Locale;
  initialTheme: Theme;
};

const THEMES: readonly Theme[] = ["light", "dark"];

/** Application shell: localisation, theme and the session, then the current page. */
export function App({ initialLocale, initialTheme }: AppProps) {
  const [locale, setLocale] = useState<Locale>(initialLocale);
  const [theme, setTheme] = useState<Theme>(initialTheme);
  const l10n = useMemo(() => createLocalization(locale), [locale]);

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  return (
    <LocalizationProvider l10n={l10n}>
      <Shell locale={locale} setLocale={setLocale} theme={theme} setTheme={setTheme} />
    </LocalizationProvider>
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
    };

/** Seconds before the idle timeout at which the page warns (WCAG 2.2.1). */
export const IDLE_WARNING_SECS = 120;

function Shell({
  locale,
  setLocale,
  theme,
  setTheme,
}: {
  locale: Locale;
  setLocale: (l: Locale) => void;
  theme: Theme;
  setTheme: (t: Theme) => void;
}) {
  const t = useT();
  const route = useRoute();
  const [session, setSession] = useState<SessionState>({ kind: "loading" });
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
        <header className="lp-topbar">
          <div>
            <h1 className="lp-brand">
              <a href={href({ name: "dashboard" })}>{t("app-name")}</a>
            </h1>
            <p className="lp-tagline">{t("app-tagline")}</p>
          </div>
          {session.kind === "user" && <MainNav route={route} user={session.user} />}
          <div className="lp-controls">
            <fieldset className="lp-segmented">
              <legend>{t("nav-language")}</legend>
              {SUPPORTED_LOCALES.map((code) => (
                <button
                  key={code}
                  type="button"
                  className="lp-button"
                  lang={code}
                  aria-pressed={code === locale}
                  onClick={() => setLocale(code)}
                >
                  {code.toUpperCase()}
                </button>
              ))}
            </fieldset>
            <fieldset className="lp-segmented">
              <legend>{t("nav-theme")}</legend>
              {THEMES.map((th) => (
                <button
                  key={th}
                  type="button"
                  className="lp-button"
                  aria-pressed={th === theme}
                  onClick={() => setTheme(th)}
                >
                  {t(`theme-${th}`)}
                </button>
              ))}
            </fieldset>
            {session.kind === "user" && (
              <div className="lp-user">
                <span>
                  <span className="lp-visually-hidden">{t("signed-in-as")} </span>
                  {session.user.display_name}
                  {session.user.admin && <span className="lp-chip">{t("admin")}</span>}
                </span>
                <Notifications routeKey={href(route)} />
                <a
                  className="lp-button"
                  href={href({ name: "account" })}
                  aria-current={route.name === "account" ? "page" : undefined}
                >
                  {t("nav-account")}
                </a>
                <button type="button" className="lp-button" onClick={() => void logout()}>
                  {t("logout")}
                </button>
              </div>
            )}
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
        {session.kind === "anonymous" && <LoginPage onLogin={accept} expired={session.expired} />}
        {session.kind === "user" && (
          <Page route={route} user={session.user} twoAdminRule={session.twoAdminRule} />
        )}
        <footer className="lp-footer">
          <p>{t("home-disclaimer")}</p>
        </footer>
        {session.kind === "user" && <IdleWarning idleSecs={session.idleSecs} />}
      </div>
    </SsoContext.Provider>
  );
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
  const items: { name: "dashboard" | "projects" | "users"; label: string }[] = [
    { name: "dashboard", label: t("nav-dashboard") },
    { name: "projects", label: t("nav-projects") },
    ...(user.admin ? [{ name: "users" as const, label: t("nav-users") }] : []),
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
}: {
  route: Route;
  user: UserInfo;
  twoAdminRule: boolean;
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
      <p>
        <a href={href({ name: "projects" })}>{t("back-to-projects")}</a>
      </p>
    </main>
  );
}
