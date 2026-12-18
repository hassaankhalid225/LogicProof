import { LocalizationProvider } from "@fluent/react";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AnalysisJob, ProjectDetail, UserInfo } from "../api/types";
import { createLocalization } from "../i18n";
import { ENGINEER, fetchStub } from "../test/fixtures";
import { AccountPage } from "./AccountPage";
import { AdminUsersPage } from "./AdminUsersPage";
import { DashboardPage } from "./DashboardPage";
import { ProjectPage } from "./ProjectPage";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const ADMIN: UserInfo = {
  actor_id: "person-00000000000000aa",
  username: "admin",
  display_name: "Ada Admin",
  admin: true,
};
const RITA: UserInfo = {
  actor_id: "person-00000000000000bb",
  username: "rita",
  display_name: "Rita Reviewer",
  admin: false,
};

function wrap(node: React.ReactNode) {
  return render(
    <LocalizationProvider l10n={createLocalization("en")}>{node}</LocalizationProvider>,
  );
}

describe("AdminUsersPage", () => {
  it("adds a user, clears both password fields and never shows the password", async () => {
    const stub = fetchStub({
      "GET /api/v1/users": { status: 200, body: [ADMIN] },
      "POST /api/v1/users": { status: 201, body: RITA },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<AdminUsersPage />);
    expect(await screen.findByRole("cell", { name: "Ada Admin" })).toBeDefined();
    const pw = screen.getByLabelText(/^Initial password/) as HTMLInputElement;
    const confirm = screen.getByLabelText(/^Repeat the password/) as HTMLInputElement;
    expect(pw.type).toBe("password");
    expect(pw.autocomplete).toBe("new-password");
    fireEvent.change(screen.getByLabelText(/^Username/), { target: { value: "rita" } });
    fireEvent.change(screen.getByLabelText(/^Display name/), {
      target: { value: "Rita Reviewer" },
    });
    // Mismatch: refused locally, both fields cleared, nothing sent.
    fireEvent.change(pw, { target: { value: "a-long-secret-1" } });
    fireEvent.change(confirm, { target: { value: "a-long-secret-2" } });
    fireEvent.click(screen.getByRole("button", { name: "Add user" }));
    expect(await screen.findByText("The two passwords are not the same.")).toBeDefined();
    expect(pw.value).toBe("");
    expect(confirm.value).toBe("");
    expect(stub.calls.filter((c) => c.method === "POST")).toEqual([]);

    fireEvent.change(pw, { target: { value: "a-long-secret-1" } });
    fireEvent.change(confirm, { target: { value: "a-long-secret-1" } });
    fireEvent.click(screen.getByRole("button", { name: "Add user" }));
    expect(
      await screen.findByText("Account rita added. The password is not shown again."),
    ).toBeDefined();
    const post = stub.calls.find((c) => c.method === "POST");
    expect(post?.body).toEqual({
      username: "rita",
      display_name: "Rita Reviewer",
      password: "a-long-secret-1",
      admin: false,
    });
    expect(pw.value).toBe("");
    expect(confirm.value).toBe("");
    expect(document.body.textContent).not.toContain("a-long-secret-1");
  });

  it("shows the server's reason when the account is refused", async () => {
    const stub = fetchStub({
      "GET /api/v1/users": { status: 200, body: [ADMIN] },
      "POST /api/v1/users": {
        status: 409,
        body: { type: "about:blank", title: "", status: 409, code: "user.exists", detail: "" },
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<AdminUsersPage />);
    await screen.findByRole("cell", { name: "Ada Admin" });
    fireEvent.change(screen.getByLabelText(/^Username/), { target: { value: "admin" } });
    fireEvent.change(screen.getByLabelText(/^Display name/), { target: { value: "X" } });
    fireEvent.change(screen.getByLabelText(/^Initial password/), {
      target: { value: "a-long-secret-1" },
    });
    fireEvent.change(screen.getByLabelText(/^Repeat the password/), {
      target: { value: "a-long-secret-1" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Add user" }));
    expect(await screen.findByText("An account with this username already exists.")).toBeDefined();
    expect((screen.getByLabelText(/^Initial password/) as HTMLInputElement).value).toBe("");
  });
});

describe("audit export (ADR-0034 Q-34-4)", () => {
  it("offers the product-defect entries as a file to send by hand", async () => {
    const stub = fetchStub({ "GET /api/v1/users": { status: 200, body: [ADMIN] } });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<AdminUsersPage me={ADMIN} />);
    await screen.findByRole("cell", { name: "Ada Admin" });
    const region = screen.getByRole("region", { name: "Audit log export" });
    const pd = within(region).getByRole("link", { name: "Download product-defect entries" });
    expect(pd.getAttribute("href")).toBe("/api/v1/audit/export?action=product-defect");
    expect(pd.hasAttribute("download")).toBe(true);
    expect(
      within(region)
        .getByRole("link", { name: "Download the whole audit log" })
        .getAttribute("href"),
    ).toBe("/api/v1/audit/export");
    // Nothing is sent by the page itself.
    expect(stub.calls.every((c) => c.method === "GET" && c.url === "/api/v1/users")).toBe(true);
  });
});

describe("account lifecycle (M8 review F-11)", () => {
  it("disables another account and offers no actions on one's own", async () => {
    const stub = fetchStub({
      "GET /api/v1/users": { status: 200, body: [ADMIN, RITA] },
      "PUT /api/v1/users/rita": { status: 200, body: { ...RITA, disabled: true } },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<AdminUsersPage me={ADMIN} />);
    await screen.findByRole("cell", { name: "Rita Reviewer" });
    expect(screen.queryByRole("button", { name: "Disable: admin" })).toBeNull();
    expect(screen.getByText("Your account")).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Disable: rita" }));
    expect(await screen.findByText(/^Account rita changed\./)).toBeDefined();
    const put = stub.calls.find((c) => c.method === "PUT");
    expect(put?.url).toBe("/api/v1/users/rita");
    expect(put?.body).toEqual({ disabled: true });
  });

  it("resets another account's password and clears the fields", async () => {
    const stub = fetchStub({
      "GET /api/v1/users": { status: 200, body: [ADMIN, RITA] },
      "PUT /api/v1/users/rita/password": { status: 204 },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<AdminUsersPage me={ADMIN} />);
    await screen.findByRole("cell", { name: "Rita Reviewer" });
    const who = screen.getByLabelText(/^Account/) as HTMLSelectElement;
    // Only other accounts are offered.
    expect(who.options).toHaveLength(2);
    fireEvent.change(who, { target: { value: "rita" } });
    const pw = screen.getByLabelText(/^New password/) as HTMLInputElement;
    fireEvent.change(pw, { target: { value: "a-long-reset-1" } });
    fireEvent.change(screen.getByLabelText(/^Repeat the new password/), {
      target: { value: "a-long-reset-1" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Set new password" }));
    expect(await screen.findByText(/^New password set for rita\./)).toBeDefined();
    const put = stub.calls.find((c) => c.method === "PUT");
    expect(put?.body).toEqual({ password: "a-long-reset-1" });
    expect(pw.value).toBe("");
    expect(document.body.textContent).not.toContain("a-long-reset-1");
  });

  it("lets a user change their own password", async () => {
    const stub = fetchStub({ "PUT /api/v1/session/password": { status: 204 } });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<AccountPage user={{ ...RITA, password_set_by_other: true }} />);
    expect(screen.getByText(/^Your password was set by an administrator/)).toBeDefined();
    const fill = (label: RegExp, value: string) =>
      fireEvent.change(screen.getByLabelText(label), { target: { value } });
    // Mismatch: nothing sent, fields cleared.
    fill(/^Current password/, "old-secret-123");
    fill(/^New password/, "new-secret-1234");
    fill(/^Repeat the password/, "new-secret-9999");
    fireEvent.click(screen.getByRole("button", { name: "Change password" }));
    expect(await screen.findByText("The two passwords are not the same.")).toBeDefined();
    expect(stub.calls).toEqual([]);
    fill(/^Current password/, "old-secret-123");
    fill(/^New password/, "new-secret-1234");
    fill(/^Repeat the password/, "new-secret-1234");
    fireEvent.click(screen.getByRole("button", { name: "Change password" }));
    expect(await screen.findByText("Your password was changed.")).toBeDefined();
    expect(stub.calls[0]?.body).toEqual({
      current_password: "old-secret-123",
      new_password: "new-secret-1234",
    });
    expect((screen.getByLabelText(/^Current password/) as HTMLInputElement).value).toBe("");
  });
});

function project(over: Partial<ProjectDetail> = {}): ProjectDetail {
  return {
    id: "P-0001",
    name: "Press line",
    my_roles: [],
    members: [
      {
        person: { actor_id: ENGINEER.user.actor_id, display_name: "Erik Engineer" },
        username: "eng",
        roles: ["author"],
      },
    ],
    analyses: [],
    can_create_analysis: false,
    input_root_label: "inputs",
    ...over,
  };
}

describe("ProjectPage members", () => {
  it("lets an administrator set a person's roles", async () => {
    const stub = fetchStub({
      "GET /api/v1/projects/P-0001": { status: 200, body: project() },
      "GET /api/v1/users": { status: 200, body: [ADMIN, ENGINEER.user, RITA] },
      "PUT /api/v1/projects/P-0001/members/rita": { status: 204 },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<ProjectPage pid="P-0001" user={ADMIN} />);
    expect(await screen.findByRole("rowheader", { name: "Erik Engineer" })).toBeDefined();
    const person = (await screen.findByLabelText("Person")) as HTMLSelectElement;
    // Administrators are not offered (they cannot hold project roles that review).
    await waitFor(() => expect(person.options).toHaveLength(3));
    // Choosing a member pre-selects the current roles.
    fireEvent.change(person, { target: { value: "eng" } });
    expect((screen.getByLabelText("Author") as HTMLInputElement).checked).toBe(true);
    fireEvent.change(person, { target: { value: "rita" } });
    const roles = screen.getByRole("group", { name: "Roles" });
    fireEvent.click(within(roles).getByLabelText("Safety reviewer"));
    fireEvent.click(within(roles).getByLabelText("Safety approver"));
    fireEvent.click(screen.getByRole("button", { name: "Save roles" }));
    expect(await screen.findByText("Roles of Rita Reviewer saved.")).toBeDefined();
    const put = stub.calls.find((c) => c.method === "PUT");
    expect(put?.body).toEqual({ roles: ["safety-reviewer", "safety-approver"] });
    expect(put?.headers["X-CSRF-Token"]).toBeDefined();
  });

  function fillForm(vendor = "") {
    for (const [label, value] of [
      [/^Title/, "t"],
      [/^Old version folder/, "press/old"],
      [/^New version folder/, "press/new"],
      [/^Safety-function register/, "press/register.json"],
    ] as const) {
      fireEvent.change(screen.getByLabelText(label), { target: { value } });
    }
    if (vendor !== "") {
      const group = screen.getByRole("group", { name: "Vendor compare list (optional)" });
      fireEvent.change(within(group).getByLabelText(/^Vendor compare list \(JSON\)/), {
        target: { value: vendor },
      });
    }
  }

  const job = (over: Partial<AnalysisJob> = {}): AnalysisJob => ({
    id: "job-0123456789abcdef01234567",
    project_id: "P-0001",
    state: "queued",
    created_at: "2026-12-16T09:30:00Z",
    analysis_id: null,
    error: null,
    ...over,
  });

  it("starts an analysis job with the vendor list, announces it and opens the result", async () => {
    window.location.hash = "";
    const stub = fetchStub({
      "GET /api/v1/projects/P-0001": {
        status: 200,
        body: project({ my_roles: ["author"], can_create_analysis: true }),
      },
      "POST /api/v1/projects/P-0001/analyses": { status: 202, body: job() },
      "GET /api/v1/projects/P-0001/jobs/job-0123456789abcdef01234567": {
        status: 200,
        body: job({ state: "done", analysis_id: "CA-0007" }),
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<ProjectPage pid="P-0001" user={ENGINEER.user} />);
    expect(await screen.findByRole("rowheader", { name: "Erik Engineer" })).toBeDefined();
    expect(screen.queryByRole("button", { name: "Save roles" })).toBeNull();
    expect(stub.calls.some((c) => c.url === "/api/v1/users")).toBe(false);
    // Who typed the list is the signed-in author: there is no field for it.
    expect(screen.queryByLabelText(/^Typed by/)).toBeNull();
    fillForm("press/vc.json");
    fireEvent.click(screen.getByRole("button", { name: "Run analysis" }));
    const live = await screen.findByText(
      "The analysis is queued and starts when an analysis slot is free.",
    );
    expect(live.getAttribute("aria-live")).toBe("polite");
    await waitFor(() => expect(window.location.hash).toBe("#/projects/P-0001/analyses/CA-0007"), {
      timeout: 3000,
    });
    const post = stub.calls.find((c) => c.method === "POST");
    expect(post?.body).toEqual({
      title: "t",
      old_path: "press/old",
      new_path: "press/new",
      register_path: "press/register.json",
      hints_path: null,
      vendor_compare_path: "press/vc.json",
    });
    window.location.hash = "";
  });

  it("shows why a job failed", async () => {
    const stub = fetchStub({
      "GET /api/v1/projects/P-0001": {
        status: 200,
        body: project({ my_roles: ["author"], can_create_analysis: true }),
      },
      "POST /api/v1/projects/P-0001/analyses": {
        status: 202,
        body: job({ state: "running" }),
      },
      "GET /api/v1/projects/P-0001/jobs/job-0123456789abcdef01234567": {
        status: 200,
        body: job({
          state: "failed",
          error: { code: "analysis.timeout", detail: "took longer than 1800 s" },
        }),
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<ProjectPage pid="P-0001" user={ENGINEER.user} />);
    await screen.findByRole("rowheader", { name: "Erik Engineer" });
    fillForm();
    fireEvent.click(screen.getByRole("button", { name: "Run analysis" }));
    expect(
      await screen.findByText(
        "The analysis is running. This page opens the result when it is ready.",
      ),
    ).toBeDefined();
    expect(
      await screen.findByText(
        "The analysis took longer than the time limit set by the administrator and was stopped.",
        {},
        { timeout: 3000 },
      ),
    ).toBeDefined();
    expect(stub.calls.filter((c) => c.method === "POST")).toHaveLength(1);
  });

  it("names the graph size setting when the project is too large (ADR-0060)", async () => {
    const stub = fetchStub({
      "GET /api/v1/projects/P-0001": {
        status: 200,
        body: project({ my_roles: ["author"], can_create_analysis: true }),
      },
      "POST /api/v1/projects/P-0001/analyses": { status: 202, body: job() },
      "GET /api/v1/projects/P-0001/jobs/job-0123456789abcdef01234567": {
        status: 200,
        body: job({
          state: "failed",
          error: {
            code: "analysis.too-large",
            detail:
              "the ci graph of this project would have more than 1000 op and call-linkage nodes",
          },
        }),
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<ProjectPage pid="P-0001" user={ENGINEER.user} />);
    await screen.findByRole("rowheader", { name: "Erik Engineer" });
    fillForm();
    fireEvent.click(screen.getByRole("button", { name: "Run analysis" }));
    // An alert (announced, 4.1.3) that names the setting and what to do, not "internal".
    const alert = await screen.findByRole("alert", {}, { timeout: 3000 });
    expect(alert.textContent).toContain("analysis.max_counted_nodes");
    expect(alert.textContent).toContain("Analyse a smaller folder");
    expect(alert.textContent).not.toContain("server log");
  });
});

describe("DashboardPage", () => {
  it("shows counts, reviews waiting for me and flagged verdicts", async () => {
    const summary = {
      id: "CA-0001",
      project_id: "P-0001",
      title: "Release AND to OR",
      status: "in-review" as const,
      author: { actor_id: ENGINEER.user.actor_id, display_name: "Erik Engineer" },
      created_at: "2026-12-16T09:30:00Z",
      counts: { affected: 1, not_affected: 1, unknown: 0 },
      unresolved_calls: 0,
    };
    const stub = fetchStub({
      "GET /api/v1/dashboard": {
        status: 200,
        body: {
          projects: [
            {
              id: "P-0001",
              name: "Press line",
              my_roles: ["safety-approver"],
              can_read: true,
              status_counts: {
                draft: 2,
                in_review: 1,
                approved: 0,
                rejected: 0,
                needs_analysis: 0,
              },
              waiting_for_me: [summary],
              recent_flags: [
                {
                  analysis: summary,
                  function_id: "SF-03",
                  function_name: "Two-hand control",
                  verdict: "affected",
                },
              ],
            },
          ],
        },
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<DashboardPage user={RITA} />);
    const counts = await screen.findByRole("heading", { name: "Analyses by status" });
    const list = counts.nextElementSibling as HTMLElement;
    expect(within(list).getByText("Draft").nextElementSibling?.textContent).toBe("2");
    expect(within(list).getByText("In review").nextElementSibling?.textContent).toBe("1");
    const waiting = screen.getByRole("table", { name: "Waiting for your decision" });
    expect(within(waiting).getByRole("link", { name: "CA-0001 Release AND to OR" })).toBeDefined();
    const flags = screen.getByRole("table", { name: "Recently flagged safety functions" });
    expect(within(flags).getByText("Affected")).toBeDefined();
    expect(within(flags).getByRole("rowheader").textContent).toBe("SF-03 Two-hand control");
  });

  it("tells administrators that they see counts only", async () => {
    const stub = fetchStub({
      "GET /api/v1/dashboard": {
        status: 200,
        body: {
          projects: [
            {
              id: "P-0001",
              name: "Press line",
              my_roles: [],
              can_read: false,
              status_counts: {
                draft: 0,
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
    wrap(<DashboardPage user={ADMIN} />);
    expect(await screen.findByText(/you see the number of analyses only/)).toBeDefined();
    expect(screen.queryByRole("table")).toBeNull();
  });
});
