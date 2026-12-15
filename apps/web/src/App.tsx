import { LocalizationProvider, Localized } from "@fluent/react";
import { useEffect, useMemo, useState } from "react";
import { createLocalization, type Locale, SUPPORTED_LOCALES } from "./i18n";
import { HomePage } from "./pages/HomePage";

export type Theme = "light" | "dark";

type AppProps = {
  initialLocale: Locale;
  initialTheme: Theme;
};

const THEMES: readonly Theme[] = ["light", "dark"];

/** Application shell: top bar with language and theme switches, then the current page. */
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
      <div className="lp-shell">
        <header className="lp-topbar">
          <div>
            <Localized id="app-name">
              <h1 className="lp-brand">LogicProof</h1>
            </Localized>
            <Localized id="app-tagline">
              <p className="lp-tagline">…</p>
            </Localized>
          </div>
          <div className="lp-controls">
            <fieldset className="lp-segmented">
              <Localized id="nav-language">
                <legend>Language</legend>
              </Localized>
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
              <Localized id="nav-theme">
                <legend>Theme</legend>
              </Localized>
              {THEMES.map((t) => (
                <Localized key={t} id={`theme-${t}`}>
                  <button
                    type="button"
                    className="lp-button"
                    aria-pressed={t === theme}
                    onClick={() => setTheme(t)}
                  >
                    {t}
                  </button>
                </Localized>
              ))}
            </fieldset>
          </div>
        </header>
        <HomePage />
        <footer className="lp-footer">
          <Localized id="home-disclaimer">
            <p>…</p>
          </Localized>
        </footer>
      </div>
    </LocalizationProvider>
  );
}
