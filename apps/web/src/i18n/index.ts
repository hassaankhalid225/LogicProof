// Fluent setup (ADR-0017). The .ftl files at the repo root are shared with the Rust crates
// (lp-i18n), so UI and reports use the same wording.
import { FluentBundle, FluentResource } from "@fluent/bundle";
import { negotiateLanguages } from "@fluent/langneg";
import { ReactLocalization } from "@fluent/react";
import deRelease from "../../../../locales/de/release.ftl?raw";
import deRender from "../../../../locales/de/render.ftl?raw";
import deReview from "../../../../locales/de/review.ftl?raw";
import deRules from "../../../../locales/de/rules.ftl?raw";
import deSso from "../../../../locales/de/sso.ftl?raw";
import deTrace from "../../../../locales/de/trace.ftl?raw";
import de from "../../../../locales/de/web.ftl?raw";
import enRelease from "../../../../locales/en/release.ftl?raw";
import enRender from "../../../../locales/en/render.ftl?raw";
import enReview from "../../../../locales/en/review.ftl?raw";
import enRules from "../../../../locales/en/rules.ftl?raw";
import enSso from "../../../../locales/en/sso.ftl?raw";
import enTrace from "../../../../locales/en/trace.ftl?raw";
import en from "../../../../locales/en/web.ftl?raw";

export const SUPPORTED_LOCALES = ["en", "de"] as const;
export type Locale = (typeof SUPPORTED_LOCALES)[number];
export const DEFAULT_LOCALE: Locale = "en";

/**
 * Raw Fluent sources per locale (exported for coverage tests): `web.ftl`, then `review.ftl`
 * (finding dispositions, comments, notifications; ADR-0034), then the safety rule titles,
 * statuses and messages shared with the report (`rules.ftl`, ADR-0038), then the rendering
 * messages shared with lp-render and the diff page (`render.ftl`, ADR-0035), then `trace.ftl`
 * (traceability graph; ADR-0039), then the release pack, Releases and Serial timeline messages
 * shared with lp-pack (`release.ftl`, ADR-0040), then `sso.ftl` (single sign-on; ADR-0041).
 */
export const FTL_SOURCES: Readonly<Record<Locale, string>> = {
  en: `${en}\n${enReview}\n${enRules}\n${enRender}\n${enTrace}\n${enRelease}\n${enSso}`,
  de: `${de}\n${deReview}\n${deRules}\n${deRender}\n${deTrace}\n${deRelease}\n${deSso}`,
};

function isLocale(value: string): value is Locale {
  return (SUPPORTED_LOCALES as readonly string[]).includes(value);
}

/** Picks the best supported locale for the browser's language list. */
export function negotiateLocale(requested: readonly string[]): Locale {
  const [best] = negotiateLanguages(requested, SUPPORTED_LOCALES, {
    defaultLocale: DEFAULT_LOCALE,
    strategy: "lookup",
  });
  return best !== undefined && isLocale(best) ? best : DEFAULT_LOCALE;
}

function bundleFor(locale: Locale): FluentBundle {
  // No bidi isolation marks: both locales are left-to-right, and hidden U+2068/U+2069 would
  // end up in copied ids, paths and hashes.
  const bundle = new FluentBundle(locale, { useIsolating: false });
  const errors = bundle.addResource(new FluentResource(FTL_SOURCES[locale]));
  if (errors.length > 0) {
    throw new Error(`Invalid Fluent resource for ${locale}: ${errors.map(String).join("; ")}`);
  }
  return bundle;
}

/** Localization for `locale`, falling back to English for any missing message. */
export function createLocalization(locale: Locale): ReactLocalization {
  const chain = locale === DEFAULT_LOCALE ? [locale] : [locale, DEFAULT_LOCALE];
  return new ReactLocalization(chain.map(bundleFor));
}

/** Message lookup for the current locale. */
export type Translate = (id: string, args?: Record<string, string | number>) => string;

/** Fluent id of an API error code: `four-eyes.author` → `error-four-eyes-author`. */
export function errorMessageId(code: string): string {
  return `error-${code.replace(/[^A-Za-z0-9-]/g, "-")}`;
}
