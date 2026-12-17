import { LocalizationProvider } from "@fluent/react";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import type { AnalysisDetail, UserInfo } from "./api/types";
import { ReviewPanel } from "./components/ReviewPanel";
import { SsoRequests } from "./components/SsoRequests";
import { createLocalization } from "./i18n";
import { AccountPage } from "./pages/AccountPage";
import { LoginPage } from "./pages/LoginPage";
import { SsoContext, type SsoState, takeSsoNotice } from "./sso";
import { analysisDetail, ENGINEER, fetchStub } from "./test/fixtures";

beforeEach(() => {
  window.location.hash = "";
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const MOCK: SsoState = { authMethod: "password", provider: "Mock IdP" };
const SSO_SESSION: SsoState = { authMethod: "sso", provider: "Mock IdP" };

function wrap(node: ReactNode, sso: SsoState = MOCK, locale: "en" | "de" = "en") {
  return render(
    <LocalizationProvider l10n={createLocalization(locale)}>
      <SsoContext.Provider value={sso}>{node}</SsoContext.Provider>
    </LocalizationProvider>,
  );
}

function approvable(): AnalysisDetail {
  return analysisDetail({
    actions: {
      submit: { allowed: false, reason: "workflow.status" },
      approve: { allowed: true, reason: null },
      reject: { allowed: true, reason: null },
      needs_analysis: { allowed: true, reason: null },
    },
  });
}

describe("takeSsoNotice", () => {
  const at = (search: string) => {
    const replaceState = vi.fn();
    const n = takeSsoNotice({ search, pathname: "/", hash: "#/account" }, { replaceState });
    return { n, replaceState };
  };

  it("reads the server's result and cleans the address, keeping the route", () => {
    const { n, replaceState } = at("?sso=linked");
    expect(n).toEqual({ kind: "success", code: "linked" });
    expect(replaceState).toHaveBeenCalledWith(null, "", "/#/account");
    expect(at("?sso=reauth-ok").n).toEqual({ kind: "success", code: "reauth-ok" });
    expect(at("?sso_error=sso.pending").n).toEqual({
      kind: "danger",
      code: "sso.pending",
      reauth: false,
    });
    expect(at("?sso_error=sso.reauth-stale&sso_purpose=reauth").n).toEqual({
      kind: "danger",
      code: "sso.reauth-stale",
      reauth: true,
    });
  });

  it("ignores anything else", () => {
    expect(at("").n).toBeNull();
    expect(at("?other=1").n).toBeNull();
    expect(at("?other=1").replaceState).not.toHaveBeenCalled();
    // Not an SSO code, or not a code at all: no message, but the address is cleaned.
    for (const q of ["?sso=pwned", "?sso_error=auth.invalid", "?sso_error=%3Cscript%3E"]) {
      const { n, replaceState } = at(q);
      expect(n).toBeNull();
      expect(replaceState).toHaveBeenCalled();
    }
  });
});

describe("LoginPage", () => {
  it("offers single sign-on when the server has it", () => {
    wrap(<LoginPage onLogin={() => undefined} />);
    const link = screen.getByRole("link", { name: "Sign in with Mock IdP" });
    expect(link.getAttribute("href")).toBe("/api/v1/sso/login");
    expect(link.getAttribute("aria-describedby")).not.toBeNull();
    // Local accounts stay available (ADR-0011 option A).
    expect(screen.getByLabelText("Password")).toBeDefined();
  });

  it("shows only the local form without single sign-on", () => {
    wrap(<LoginPage onLogin={() => undefined} />, { authMethod: "password", provider: null });
    expect(screen.queryByRole("link", { name: /Sign in with/ })).toBeNull();
  });

  it("is translated", () => {
    wrap(<LoginPage onLogin={() => undefined} />, MOCK, "de");
    expect(screen.getByRole("link", { name: "Mit Mock IdP anmelden" })).toBeDefined();
  });
});

describe("ReviewPanel with a single sign-on session", () => {
  it("asks for a fresh sign-in at the provider instead of a password", async () => {
    const stub = fetchStub({
      "GET /api/v1/session/reauth": { status: 200, body: { fresh: false } },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(
      <ReviewPanel detail={approvable()} pid="P-0001" onChange={() => undefined} />,
      SSO_SESSION,
    );
    expect(screen.queryByLabelText(/^Your password/)).toBeNull();
    const link = screen.getByRole("link", { name: /Sign in again at Mock IdP/ });
    expect(link.getAttribute("href")).toBe("/api/v1/sso/login?purpose=reauth");
    expect(link.getAttribute("target")).toBe("_blank");
    expect(link.getAttribute("rel")).toContain("noopener");
    expect(link.textContent).toContain("(opens in a new tab)");
    expect(await screen.findByText(/Not confirmed yet/)).toBeDefined();
    fireEvent.change(screen.getByLabelText(/^Reason/, { selector: "textarea[id$=-reason]" }), {
      target: { value: "Re-test VT-03 planned and evidence path checked." },
    });
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain(
      "Sign in again at the identity provider before you approve.",
    );
    expect(stub.calls.every((c) => c.method === "GET")).toBe(true);
  });

  it("approves without a password once the provider sign-in is fresh", async () => {
    const approved = analysisDetail({
      summary: { ...analysisDetail().summary, status: "approved" },
    });
    const stub = fetchStub({
      "GET /api/v1/session/reauth": { status: 200, body: { fresh: true } },
      "POST /api/v1/projects/P-0001/analyses/CA-0001/decisions": { status: 200, body: approved },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(
      <ReviewPanel detail={approvable()} pid="P-0001" onChange={() => undefined} username="eng" />,
      SSO_SESSION,
    );
    expect(
      await screen.findByText("Confirmed at Mock IdP. Approve within 5 minutes."),
    ).toBeDefined();
    // No hidden username field for password managers: there is no password.
    expect(document.querySelector('input[autocomplete="username"]')).toBeNull();
    fireEvent.change(screen.getByLabelText(/^Reason/, { selector: "textarea[id$=-reason]" }), {
      target: { value: "Re-test VT-03 planned and evidence path checked." },
    });
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    expect(
      await screen.findByText("Approved. The signed change record was created."),
    ).toBeDefined();
    const post = stub.calls.find((c) => c.method === "POST");
    expect(post?.body).toEqual({
      action: "approve",
      reason: "Re-test VT-03 planned and evidence path checked.",
      statement_confirmed: true,
    });
  });

  it("explains a refused confirmation in single sign-on terms", async () => {
    const stub = fetchStub({
      "GET /api/v1/session/reauth": { status: 200, body: { fresh: true } },
      "POST /api/v1/projects/P-0001/analyses/CA-0001/decisions": {
        status: 403,
        body: { status: 403, code: "reauth.failed", detail: "" },
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(
      <ReviewPanel detail={approvable()} pid="P-0001" onChange={() => undefined} />,
      SSO_SESSION,
    );
    await screen.findByText(/Confirmed at Mock IdP/);
    fireEvent.change(screen.getByLabelText(/^Reason/, { selector: "textarea[id$=-reason]" }), {
      target: { value: "Re-test VT-03 planned and evidence path checked." },
    });
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("older than 5 minutes or already used");
    // The error links to the provider sign-in link.
    const errLink = screen.getByRole("link", { name: /older than 5 minutes/ });
    expect(errLink.getAttribute("href")).toBe(
      `#${screen.getByRole("link", { name: /Sign in again at Mock IdP/ }).id}`,
    );
  });

  it("clears the error of an earlier attempt once the provider confirms and the approval succeeds", async () => {
    const approved = analysisDetail({
      summary: { ...analysisDetail().summary, status: "approved" },
    });
    const routes: Record<string, { status: number; body?: unknown }> = {
      "GET /api/v1/session/reauth": { status: 200, body: { fresh: false } },
      "POST /api/v1/projects/P-0001/analyses/CA-0001/decisions": { status: 200, body: approved },
    };
    const stub = fetchStub(routes);
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(
      <ReviewPanel detail={approvable()} pid="P-0001" onChange={() => undefined} />,
      SSO_SESSION,
    );
    expect(await screen.findByText(/Not confirmed yet/)).toBeDefined();
    fireEvent.change(screen.getByLabelText(/^Reason/, { selector: "textarea[id$=-reason]" }), {
      target: { value: "Re-test VT-03 planned and evidence path checked." },
    });
    fireEvent.click(screen.getByRole("checkbox"));
    // First attempt: no fresh sign-in yet, the form says so.
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    expect(screen.getByRole("alert").textContent).toContain("The action was not carried out");
    // The person signs in again at the provider; the confirmation replaces the error.
    routes["GET /api/v1/session/reauth"] = { status: 200, body: { fresh: true } };
    fireEvent.click(screen.getByRole("button", { name: /Check/ }));
    expect(
      await screen.findByText("Confirmed at Mock IdP. Approve within 5 minutes."),
    ).toBeDefined();
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    expect(
      await screen.findByText("Approved. The signed change record was created."),
    ).toBeDefined();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByText("The action was not carried out")).toBeNull();
  });

  it("clears a refused attempt's error when a later approval succeeds", async () => {
    const approved = analysisDetail({
      summary: { ...analysisDetail().summary, status: "approved" },
    });
    const routes: Record<string, { status: number; body?: unknown }> = {
      "GET /api/v1/session/reauth": { status: 200, body: { fresh: true } },
      "POST /api/v1/projects/P-0001/analyses/CA-0001/decisions": {
        status: 409,
        body: { status: 409, code: "workflow.conflict", detail: "" },
      },
    };
    const stub = fetchStub(routes);
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(
      <ReviewPanel detail={approvable()} pid="P-0001" onChange={() => undefined} />,
      SSO_SESSION,
    );
    await screen.findByText(/Confirmed at Mock IdP/);
    const fill = () => {
      fireEvent.change(screen.getByLabelText(/^Reason/, { selector: "textarea[id$=-reason]" }), {
        target: { value: "Re-test VT-03 planned and evidence path checked." },
      });
      const box = screen.getByRole("checkbox") as HTMLInputElement;
      if (!box.checked) fireEvent.click(box);
    };
    fill();
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    expect((await screen.findByRole("alert")).textContent).toContain(
      "The action was not carried out",
    );
    routes["POST /api/v1/projects/P-0001/analyses/CA-0001/decisions"] = {
      status: 200,
      body: approved,
    };
    fill();
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    expect(
      await screen.findByText("Approved. The signed change record was created."),
    ).toBeDefined();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps the password for a password session", () => {
    vi.stubGlobal("fetch", vi.fn());
    wrap(<ReviewPanel detail={approvable()} pid="P-0001" onChange={() => undefined} />);
    expect(screen.getByLabelText(/^Your password/)).toBeDefined();
    expect(screen.queryByRole("link", { name: /Sign in again/ })).toBeNull();
  });
});

describe("AccountPage", () => {
  const user: UserInfo = { ...ENGINEER.user, has_password: true, sso_linked: false };
  const ISSUER = "http://127.0.0.1:9100";
  const linked = (by: "self" | "administrator" | "just-in-time", has_password = true) => ({
    status: 200,
    body: {
      identities: [
        {
          issuer: ISSUER,
          subject: "erik-idp",
          provider: "Mock IdP",
          linked_at: "2026-12-17T09:30:00Z",
          linked_by: by,
        },
      ],
      has_password,
    },
  });
  const none = { status: 200, body: { identities: [], has_password: true } };

  it("asks for the password before it sends the browser to the provider", async () => {
    const stub = fetchStub({
      "GET /api/v1/session/sso": none,
      "POST /api/v1/session/sso/link": { status: 204 },
    });
    vi.stubGlobal("fetch", stub.impl);
    const assign = vi.fn();
    vi.stubGlobal("location", { ...window.location, assign });
    wrap(<AccountPage user={user} />);
    // No direct link to the provider any more: a button opens the proof form.
    const open = await screen.findByRole("button", { name: "Link Mock IdP" });
    expect(screen.queryByRole("link", { name: /Link/ })).toBeNull();
    fireEvent.click(open);
    const field = screen.getByLabelText("Your password (required)");
    expect(document.activeElement).toBe(field);
    const go = screen.getByRole("button", { name: "Confirm and continue to Mock IdP" });
    fireEvent.click(go);
    expect((await screen.findByRole("alert")).textContent).toContain("Enter your password.");
    expect(field.getAttribute("aria-invalid")).toBe("true");
    expect(stub.calls.some((c) => c.method === "POST")).toBe(false);
    fireEvent.change(field, { target: { value: "engineer-pass-1" } });
    fireEvent.click(go);
    await waitFor(() => expect(assign).toHaveBeenCalledWith("/api/v1/sso/login?purpose=link"));
    const post = stub.calls.find((c) => c.method === "POST");
    expect(post?.url).toBe("/api/v1/session/sso/link");
    expect(post?.body).toEqual({ password: "engineer-pass-1" });
    expect((field as HTMLInputElement).value).toBe("");
  });

  it("does not leave for the provider when the password is wrong", async () => {
    const stub = fetchStub({
      "GET /api/v1/session/sso": none,
      "POST /api/v1/session/sso/link": {
        status: 403,
        body: { type: "about:blank", title: "", status: 403, code: "reauth.failed", detail: "" },
      },
    });
    vi.stubGlobal("fetch", stub.impl);
    const assign = vi.fn();
    vi.stubGlobal("location", { ...window.location, assign });
    wrap(<AccountPage user={user} />);
    fireEvent.click(await screen.findByRole("button", { name: "Link Mock IdP" }));
    fireEvent.change(screen.getByLabelText("Your password (required)"), {
      target: { value: "wrong" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Confirm and continue to Mock IdP" }));
    expect((await screen.findByRole("alert")).textContent).toContain(
      "The password is not correct.",
    );
    expect(assign).not.toHaveBeenCalled();
  });

  it("lists the linked identity and removes it after confirmation", async () => {
    let links: { status: number; body: unknown } = linked("self");
    const routes: Record<string, { status: number; body?: unknown }> = {
      get "GET /api/v1/session/sso"() {
        return links;
      },
      "DELETE /api/v1/session/sso": { status: 204 },
    };
    const stub = fetchStub(routes);
    vi.stubGlobal("fetch", stub.impl);
    wrap(<AccountPage user={{ ...user, sso_linked: true }} />);
    const list = await screen.findByRole("list", { name: "Linked identities" });
    expect(list.textContent).toContain(ISSUER);
    expect(list.textContent).toContain("erik-idp");
    expect(list.textContent).toContain("You, with your password as proof");
    expect(screen.getByText(/Changing your password also removes the link/)).toBeDefined();
    links = none;
    fireEvent.click(screen.getByRole("button", { name: "Remove link: Mock IdP" }));
    expect(await screen.findByText(/The link to Mock IdP was removed/)).toBeDefined();
    expect(stub.calls.some((c) => c.method === "DELETE" && c.url === "/api/v1/session/sso")).toBe(
      true,
    );
    expect(await screen.findByRole("button", { name: "Link Mock IdP" })).toBeDefined();
  });

  it("says that a password change removed the link", async () => {
    let links: { status: number; body: unknown } = linked("administrator");
    const stub = fetchStub({
      get "GET /api/v1/session/sso"() {
        return links;
      },
      "PUT /api/v1/session/password": { status: 204 },
    });
    vi.stubGlobal("fetch", stub.impl);
    wrap(<AccountPage user={{ ...user, sso_linked: true }} />);
    expect((await screen.findByRole("list")).textContent).toContain("An administrator");
    links = none;
    fireEvent.change(screen.getByLabelText("Current password (required)"), {
      target: { value: "old-pass-1" },
    });
    fireEvent.change(screen.getByLabelText("New password (required)"), {
      target: { value: "new-pass-12345" },
    });
    fireEvent.change(screen.getByLabelText("Repeat the password (required)"), {
      target: { value: "new-pass-12345" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Change password" }));
    expect(
      await screen.findByText(/The link to Mock IdP was removed with the password change/),
    ).toBeDefined();
    expect(await screen.findByRole("button", { name: "Link Mock IdP" })).toBeDefined();
  });

  it("keeps the only link of an account without a password", async () => {
    vi.stubGlobal(
      "fetch",
      fetchStub({ "GET /api/v1/session/sso": linked("just-in-time", false) }).impl,
    );
    wrap(<AccountPage user={{ ...user, has_password: false, sso_linked: true }} />, SSO_SESSION);
    const list = await screen.findByRole("list", { name: "Linked identities" });
    expect(list.textContent).toContain("Automatically at the first sign-in");
    expect(
      screen.getByText("Single sign-on with Mock IdP is linked to this account."),
    ).toBeDefined();
    expect(screen.queryByRole("button", { name: /Remove link/ })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Change your password" })).toBeNull();
  });

  it("is translated", async () => {
    vi.stubGlobal("fetch", fetchStub({ "GET /api/v1/session/sso": linked("self") }).impl);
    wrap(<AccountPage user={{ ...user, sso_linked: true }} />, MOCK, "de");
    const list = await screen.findByRole("list", { name: "Verknüpfte Identitäten" });
    expect(list.textContent).toContain("Ihnen, mit Ihrem Passwort als Nachweis");
    expect(screen.getByRole("button", { name: "Verknüpfung entfernen: Mock IdP" })).toBeDefined();
  });
});

describe("SsoRequests", () => {
  it("creates an account for a request with the provider's hints as suggestions", async () => {
    const request = {
      id: "sso-0123456789abcdef",
      issuer: "https://idp.example/realms/plant",
      subject: "248289761001",
      name_hint: "Carol Example",
      username_hint: "carol@plant.example",
      email_hint: "carol@plant.example",
      first_at: "2026-12-16T09:00:00Z",
      last_at: "2026-12-16T09:05:00Z",
      attempts: 2,
    };
    const stub = fetchStub({
      "GET /api/v1/sso/requests": { status: 200, body: [request] },
      "POST /api/v1/sso/requests/sso-0123456789abcdef/account": {
        status: 201,
        body: { ...ENGINEER.user, username: "carol", sso_linked: true, has_password: false },
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    const onCreated = vi.fn();
    wrap(<SsoRequests provider="Mock IdP" onCreated={onCreated} />);
    expect(await screen.findByText("248289761001")).toBeDefined();
    const username = screen.getByLabelText(/^Username for the new account/) as HTMLInputElement;
    expect(username.value).toBe("carol");
    expect(
      (screen.getByLabelText(/^Display name for the new account/) as HTMLInputElement).value,
    ).toBe("Carol Example");
    fireEvent.click(screen.getByRole("button", { name: "Create account" }));
    expect(await screen.findByText(/Account carol created and linked/)).toBeDefined();
    expect(onCreated).toHaveBeenCalled();
    expect(stub.calls.find((c) => c.method === "POST")?.body).toEqual({
      username: "carol",
      display_name: "Carol Example",
    });
  });
});

describe("App shell with single sign-on", () => {
  it("signs out at the provider after a single sign-on session", async () => {
    const assign = vi.fn();
    vi.stubGlobal("location", { ...window.location, assign, search: "", hash: "" });
    const stub = fetchStub({
      "GET /api/v1/session": { status: 200, body: { ...ENGINEER, auth_method: "sso" } },
      "GET /api/v1/sso": { status: 200, body: { enabled: true, display_name: "Mock IdP" } },
      "GET /api/v1/dashboard": { status: 200, body: { projects: [] } },
      "DELETE /api/v1/session": {
        status: 200,
        body: { idp_logout_url: "https://idp.example/logout?client_id=logicproof" },
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    render(<App initialLocale="en" initialTheme="light" />);
    fireEvent.click(await screen.findByRole("button", { name: "Sign out" }));
    await waitFor(() =>
      expect(assign).toHaveBeenCalledWith("https://idp.example/logout?client_id=logicproof"),
    );
  });

  it("shows the outcome of a round trip to the provider on the sign-in page", async () => {
    window.history.replaceState(null, "", "/?sso_error=sso.pending");
    const stub = fetchStub({
      "GET /api/v1/session": {
        status: 401,
        body: { status: 401, code: "auth.required", detail: "" },
      },
      "GET /api/v1/sso": { status: 200, body: { enabled: true, display_name: "Mock IdP" } },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    render(<App initialLocale="en" initialTheme="light" />);
    expect(
      await screen.findByText(/An administrator must create or approve your account/),
    ).toBeDefined();
    expect(window.location.search).toBe("");
    expect(await screen.findByRole("link", { name: "Sign in with Mock IdP" })).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(/An administrator must create/)).toBeNull();
  });
});
