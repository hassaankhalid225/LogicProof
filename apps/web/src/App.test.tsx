import { FluentResource } from "@fluent/bundle";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "./App";
import { FTL_SOURCES, negotiateLocale, SUPPORTED_LOCALES } from "./i18n";

afterEach(cleanup);

function messageIds(source: string): string[] {
  const resource = new FluentResource(source);
  return resource.body.map((entry) => entry.id).sort();
}

describe("App", () => {
  it("renders the placeholder page in English", () => {
    render(<App initialLocale="en" initialTheme="light" />);
    expect(
      screen.getByRole("heading", { level: 2, name: /which safety functions/i }),
    ).toBeDefined();
    expect(screen.getByText("Unknown")).toBeDefined();
    expect(document.documentElement.lang).toBe("en");
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("switches to German and to the dark theme", () => {
    render(<App initialLocale="en" initialTheme="light" />);
    fireEvent.click(screen.getByRole("button", { name: "DE" }));
    expect(screen.getByRole("heading", { level: 2, name: /sicherheitsfunktionen/i })).toBeDefined();
    expect(screen.getByText("Unbestimmt")).toBeDefined();
    expect(document.documentElement.lang).toBe("de");
    fireEvent.click(screen.getByRole("button", { name: "Dunkel" }));
    expect(document.documentElement.dataset.theme).toBe("dark");
  });
});

describe("i18n", () => {
  it("negotiates supported locales with English as fallback", () => {
    expect(negotiateLocale(["de-DE", "en"])).toBe("de");
    expect(negotiateLocale(["fr-FR"])).toBe("en");
    expect(negotiateLocale([])).toBe("en");
  });

  it("has the same message ids in every locale (NFR-070)", () => {
    const en = messageIds(FTL_SOURCES.en);
    expect(en.length).toBeGreaterThan(0);
    for (const locale of SUPPORTED_LOCALES) {
      expect(messageIds(FTL_SOURCES[locale])).toEqual(en);
    }
  });

  it("uses no banned claims (POLICIES_DRAFT §6.2, FR-070)", () => {
    const messages = (source: string) =>
      source
        .split("\n")
        .filter((line) => !line.startsWith("#"))
        .join("\n");
    expect(messages(FTL_SOURCES.en)).not.toMatch(
      /certif|guarantee|\bensures\b|\bproves\b|compliant|compliance/i,
    );
    expect(messages(FTL_SOURCES.de)).not.toMatch(/zertifizi|garantier|gewährleist|konformität/i);
  });
});
