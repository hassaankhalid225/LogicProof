import { FluentResource } from "@fluent/bundle";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { errorMessageId, FTL_SOURCES, negotiateLocale, SUPPORTED_LOCALES } from "./i18n";
import { ENGINEER, fetchStub } from "./test/fixtures";

const UNAUTHORIZED = {
  status: 401,
  body: { type: "about:blank", title: "", status: 401, code: "auth.required", detail: "" },
};

beforeEach(() => {
  window.location.hash = "";
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function messageIds(source: string): string[] {
  const resource = new FluentResource(source);
  return resource.body.map((entry) => entry.id).sort();
}

describe("App shell", () => {
  it("shows the login page without a session and signs in", async () => {
    const stub = fetchStub({
      "GET /api/v1/session": UNAUTHORIZED,
      "POST /api/v1/session": { status: 200, body: ENGINEER },
      "GET /api/v1/dashboard": {
        status: 200,
        body: {
          projects: [
            {
              id: "P-0001",
              name: "Press line",
              my_roles: ["author"],
              can_read: true,
              status_counts: {
                draft: 1,
                in_review: 1,
                approved: 0,
                rejected: 0,
                needs_analysis: 0,
              },
              waiting_for_me: [],
              recent_flags: [],
            },
          ],
        },
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    render(<App initialLocale="en" initialTheme="light" />);
    expect(await screen.findByRole("heading", { level: 2, name: "Sign in" })).toBeDefined();
    expect(document.documentElement.lang).toBe("en");
    expect(document.documentElement.dataset.theme).toBe("light");

    fireEvent.change(screen.getByLabelText("Username"), { target: { value: "eng" } });
    fireEvent.change(screen.getByLabelText("Password"), { target: { value: "pw" } });
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));

    expect(await screen.findByRole("link", { name: "Press line" })).toBeDefined();
    expect(screen.getByRole("heading", { level: 2, name: "Dashboard" })).toBeDefined();
    expect(screen.getByText("Erik Engineer")).toBeDefined();
    // Main navigation: the current section is marked; no admin link for an engineer.
    const nav = screen.getByRole("navigation", { name: "Main" });
    expect(nav.querySelector("[aria-current=page]")?.textContent).toBe("Dashboard");
    expect(screen.queryByRole("link", { name: "Users" })).toBeNull();
    const login = stub.calls.find((c) => c.method === "POST");
    expect(login?.body).toEqual({ username: "eng", password: "pw" });
  });

  it("shows a localised error for a refused login", async () => {
    const stub = fetchStub({
      "GET /api/v1/session": UNAUTHORIZED,
      "POST /api/v1/session": {
        status: 401,
        body: { type: "about:blank", title: "", status: 401, code: "auth.invalid", detail: "" },
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    render(<App initialLocale="de" initialTheme="light" />);
    fireEvent.change(await screen.findByLabelText("Benutzername"), { target: { value: "x" } });
    fireEvent.change(screen.getByLabelText("Passwort"), { target: { value: "y" } });
    fireEvent.click(screen.getByRole("button", { name: "Anmelden" }));
    expect(await screen.findByText("Benutzername oder Passwort ist falsch.")).toBeDefined();
  });

  it("switches to German and to the dark theme", async () => {
    vi.stubGlobal("fetch", vi.fn(fetchStub({ "GET /api/v1/session": UNAUTHORIZED }).impl));
    render(<App initialLocale="en" initialTheme="light" />);
    await screen.findByRole("heading", { level: 2, name: "Sign in" });
    fireEvent.click(screen.getByRole("button", { name: "DE" }));
    expect(screen.getByRole("heading", { level: 2, name: "Anmelden" })).toBeDefined();
    expect(document.documentElement.lang).toBe("de");
    fireEvent.click(screen.getByRole("button", { name: "Dunkel" }));
    expect(document.documentElement.dataset.theme).toBe("dark");
  });

  it("sends the CSRF token with state-changing requests", async () => {
    const stub = fetchStub({
      "GET /api/v1/session": { status: 200, body: ENGINEER },
      "GET /api/v1/dashboard": { status: 200, body: { projects: [] } },
      "DELETE /api/v1/session": { status: 204 },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    render(<App initialLocale="en" initialTheme="light" />);
    fireEvent.click(await screen.findByRole("button", { name: "Sign out" }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Sign in" })).toBeDefined());
    const del = stub.calls.find((c) => c.method === "DELETE");
    expect(del?.headers["X-CSRF-Token"]).toBe("csrf-test-token");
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

  it("has a message for every API error code", () => {
    // Codes of lp-server, lp-workflow and the client (services/api/DESIGN_NOTES.md).
    const codes = [
      "analysis.internal",
      "analysis.not-found",
      "approval.not-found",
      "api.not-found",
      "auth.expired",
      "auth.invalid",
      "auth.locked",
      "auth.required",
      "csrf.invalid",
      "comment.empty",
      "comment.invalid",
      "comment.limit",
      "disposition.kind",
      "disposition.missing",
      "dispositions.changed",
      "finding.not-found",
      "justification.invalid",
      "justification.missing",
      "justification.sentence",
      "analysis.crashed",
      "analysis.memory",
      "analysis.output-invalid",
      "analysis.output-too-large",
      "analysis.timeout",
      "analysis.too-large",
      "four-eyes.author",
      "four-eyes.disposition",
      "four-eyes.reviewer",
      "four-eyes.same-admin",
      "input.display-name",
      "input.folder",
      "input.hints-invalid",
      "input.missing",
      "input.name",
      "input.password",
      "input.password-mismatch",
      "input.register-invalid",
      "input.title",
      "input.username",
      "input.vendor-compare-invalid",
      "input.vendor-compare-typed-by",
      "input.too-large",
      "inputs.changed",
      "job.invalid",
      "job.limit",
      "job.not-found",
      "job.version",
      "sandbox.unavailable",
      "login.missing",
      "network.unreachable",
      "path.invalid",
      "path.kind",
      "path.not-found",
      "path.outside-root",
      "path.symlink",
      "project.not-found",
      "rbac.admin",
      "rbac.admin-only",
      "rbac.role",
      "reason.invalid",
      "reason.missing",
      "reason.too-short",
      "reauth.failed",
      "reauth.missing",
      "record.not-found",
      "server.busy",
      "server.internal",
      "store.unavailable",
      "statement.unconfirmed",
      "user.exists",
      "user.not-found",
      "user.self",
      "workflow.not-author",
      "workflow.status",
      "rule-set.changed",
      "audit.action-unknown",
      "audit.query-invalid",
      "audit.broken",
      // Single sign-on (ADR-0041): server codes and the client's re-authentication codes.
      "sso.not-configured",
      "sso.unavailable",
      "sso.state",
      "sso.token",
      "sso.id-token",
      "sso.reauth-stale",
      "sso.denied",
      "sso.pending",
      "sso.refused",
      "sso.link-taken",
      "sso.already-linked",
      "sso.reauth-other-user",
      "sso.reauth-not-sso",
      "sso.request-not-found",
      "sso.not-linked",
      "reauth.sso-missing",
      "reauth.sso-failed",
    ];
    const ids = new Set(messageIds(FTL_SOURCES.en));
    const missing = codes.map(errorMessageId).filter((id) => !ids.has(id));
    expect(missing).toEqual([]);
    expect(errorMessageId("four-eyes.author")).toBe("error-four-eyes-author");
  });

  it("uses no banned claims (POLICIES_DRAFT §6.2, FR-070)", () => {
    const messages = (source: string) =>
      source
        .split("\n")
        .filter((line) => !line.startsWith("#"))
        .join("\n");
    expect(messages(FTL_SOURCES.en)).not.toMatch(
      /certif|guarantee|\bensur|\bproves?\b|compliant|compliance/i,
    );
    expect(messages(FTL_SOURCES.de)).not.toMatch(
      /zertifizi|garantier|gewährleist|konformität|konform\b|stellt sicher|beweist/i,
    );
  });
});
