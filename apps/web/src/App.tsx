import { LocalizationProvider } from "@fluent/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, setCsrfToken, UNAUTHORIZED_EVENT } from "./api/client";
import type { SessionInfo, UserInfo } from "./api/types";
import { createLocalization, type Locale, SUPPORTED_LOCALES } from "./i18n";
import { useT } from "./i18n/useT";
import { AnalysisPage } from "./pages/AnalysisPage";
import { LoginPage } from "./pages/LoginPage";
import { ProjectPage } from "./pages/ProjectPage";
import { ProjectsPage } from "./pages/ProjectsPage";
import { href, type Route, useRoute } from "./router";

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

type SessionState = { kind: "loading" } | { kind: "anonymous" } | { kind: "user"; user: UserInfo };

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

  const accept = useCallback((s: SessionInfo) => {
    setCsrfToken(s.csrf_token);
    setSession({ kind: "user", user: s.user });
  }, []);

  useEffect(() => {
    api
      .session()
      .then(accept)
      // 401: not signed in. Anything else (server down) also shows the login page, which
      // reports the error when the user tries to sign in.
      .catch(() => setSession({ kind: "anonymous" }));
    const onUnauthorized = () => {
      setCsrfToken("");
      setSession({ kind: "anonymous" });
    };
    window.addEventListener(UNAUTHORIZED_EVENT, onUnauthorized);
    return () => window.removeEventListener(UNAUTHORIZED_EVENT, onUnauthorized);
  }, [accept]);

  // Per-route title (WCAG 2.4.2); pages with a loaded subject refine it.
  useEffect(() => {
    const titles: Record<Route["name"], string> = {
      projects: t("projects-heading"),
      project: t("project-heading-fallback"),
      analysis: t("analysis-title-suffix"),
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

  async function logout() {
    try {
      await api.logout();
    } catch {
      // Already signed out on the server.
    }
    setCsrfToken("");
    setSession({ kind: "anonymous" });
  }

  return (
    <div className="lp-shell">
      <a className="lp-skip" href="#main">
        {t("skip-to-content")}
      </a>
      <header className="lp-topbar">
        <div>
          <h1 className="lp-brand">
            <a href={href({ name: "projects" })}>{t("app-name")}</a>
          </h1>
          <p className="lp-tagline">{t("app-tagline")}</p>
        </div>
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
      {session.kind === "anonymous" && <LoginPage onLogin={accept} />}
      {session.kind === "user" && <Page route={route} user={session.user} />}
      <footer className="lp-footer">
        <p>{t("home-disclaimer")}</p>
      </footer>
    </div>
  );
}

function Page({ route, user }: { route: Route; user: UserInfo }) {
  const t = useT();
  switch (route.name) {
    case "projects":
      return <ProjectsPage user={user} />;
    case "project":
      return <ProjectPage key={route.pid} pid={route.pid} />;
    case "analysis":
      return <AnalysisPage key={`${route.pid}/${route.aid}`} pid={route.pid} aid={route.aid} />;
    default:
      return (
        <main className="lp-main" id="main" tabIndex={-1}>
          <h2>{t("not-found-heading")}</h2>
          <p>
            <a href={href({ name: "projects" })}>{t("back-to-projects")}</a>
          </p>
        </main>
      );
  }
}
