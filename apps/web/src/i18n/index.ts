// Fluent setup (ADR-0017). The .ftl files at the repo root are shared with the Rust crates
// (lp-i18n), so UI and reports use the same wording.
import { FluentBundle, FluentResource } from "@fluent/bundle";
import { negotiateLanguages } from "@fluent/langneg";
import { ReactLocalization } from "@fluent/react";
import de from "../../../../locales/de/web.ftl?raw";
import en from "../../../../locales/en/web.ftl?raw";

export const SUPPORTED_LOCALES = ["en", "de"] as const;
export type Locale = (typeof SUPPORTED_LOCALES)[number];
export const DEFAULT_LOCALE: Locale = "en";

/** Raw Fluent sources per locale (exported for coverage tests). */
export const FTL_SOURCES: Readonly<Record<Locale, string>> = { en, de };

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
  const bundle = new FluentBundle(locale);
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
