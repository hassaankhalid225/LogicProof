// Pre-pilot conditions (ADR-0027 conditions 1 and 6, ADR-0030, ADR-0032): the vendor
// reconciliation on the analysis page (WEB-09), the administrator chain, the two-admin rule on
// the users page, the session idle warning and the approval error summary.
import { LocalizationProvider } from "@fluent/react";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { IdleWarning } from "../App";
import type { AnalysisDetail, Reconciliation, UserInfo } from "../api/types";
import { reconRows } from "../components/Reconciliation";
import { createLocalization } from "../i18n";
import { analysisDetail, fetchStub } from "../test/fixtures";
import { AdminUsersPage } from "./AdminUsersPage";
import { AnalysisPage } from "./AnalysisPage";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const ERIK = { actor_id: "person-00000000000000ee", display_name: "Erik Engineer" };

function recon(): Reconciliation {
  return {
    schema: "logicproof.reconciliation/1",
    analysis_version: "impact-1",
    input: {
      schema: "logicproof.vendor-compare/1",
      source: "TIA Portal compare editor, typed",
      filter: "f-blocks",
      changed: [
        { name: "SafetyMain", number: 1, note: "interface" },
        { name: "F_SysGen_7", number: 7 },
        { name: "Mixer" },
      ],
      collective_signature_old: "16#1A2B_3C4D",
      collective_signature_new: "16#1a2b3c4d",
    },
    input_hash: "a1".repeat(32),
    matched: { SafetyMain: ["op changed in SafetyMain"] },
    invisible_named: [],
    established_unchanged: {},
    findings: [
      {
        kind: "R1",
        subject: "F_SysGen_7",
        text: "listed, not seen",
        candidates: [],
        blocking: true,
      },
      {
        kind: "R2",
        subject: "LockLogic",
        text: "seen, not listed",
        candidates: ["filter excludes it"],
        blocking: true,
      },
      { kind: "R3", subject: "Mixer", text: "no one-to-one match", candidates: [], blocking: true },
    ],
    notes: ["a note"],
  };
}

function withRecon(): AnalysisDetail {
  const base = analysisDetail();
  const impact = base.result.impact;
  return analysisDetail({
    inputs: {
      ...base.inputs,
      vendor_compare_path: "press/vc.json",
      vendor_compare_typed_by: ERIK.actor_id,
      vendor_compare_typist: ERIK,
      vendor_compare_sha256: "5".repeat(64),
    },
    result: {
      ...base.result,
      impact: {
        ...impact,
        diff: {
          ...impact.diff,
          changes: [
            {
              id: "c1",
              categories: ["logic"],
              tags: [],
              edits: [],
              element_new: { k: "op", name: "Line", unit: "Line" },
              source_old: [],
              source_new: [],
            },
            {
              id: "c2",
              semantic: false,
              categories: ["rename"],
              tags: [],
              edits: [],
              element_new: { k: "op", name: "Quiet", unit: "Quiet" },
              source_old: [],
              source_new: [],
            },
          ],
        },
      },
      vendor_compare: recon(),
      vendor_compare_hash: "b2".repeat(32),
    },
  });
}

function showAnalysis(detail: AnalysisDetail) {
  const stub = fetchStub({
    "GET /api/v1/projects/P-0001/analyses/CA-0001": { status: 200, body: detail },
    "GET /api/v1/projects/P-0001": {
      status: 200,
      body: {
        id: "P-0001",
        name: "Press line",
        my_roles: ["safety-approver"],
        members: [],
        analyses: [],
        can_create_analysis: false,
        input_root_label: "inputs",
      },
    },
  });
  vi.stubGlobal("fetch", vi.fn(stub.impl));
  render(
    <LocalizationProvider l10n={createLocalization("en")}>
      <AnalysisPage pid="P-0001" aid="CA-0001" username="rita" />
    </LocalizationProvider>,
  );
  return stub;
}

describe("reconciliation (WEB-09)", () => {
  it("gives every block one status, differences first, and derives out of scope", () => {
    const d = withRecon();
    const rows = reconRows(d.result.vendor_compare as Reconciliation, d.result.impact);
    expect(rows.map((r) => [r.status, r.name])).toEqual([
      ["only-vendor", "F_SysGen_7"],
      ["only-logicproof", "LockLogic"],
      ["no-match", "Mixer"],
      ["matched", "SafetyMain"],
      // Changed in the diff, neither matched nor flagged; informational records are left out.
      ["out-of-scope", "Line"],
    ]);
    expect(rows[0]?.listed).toEqual({ name: "F_SysGen_7", number: 7 });
    expect(rows[4]?.seen).toEqual(["logic"]);
  });

  it("shows the list, who typed it, each status with its meaning and the binding", async () => {
    showAnalysis(withRecon());
    const heading = await screen.findByRole("heading", {
      name: "Reconciliation with the vendor compare",
    });
    const section = heading.closest("section") as HTMLElement;
    expect(within(section).getByText(/Erik Engineer \(the signed-in author/)).toBeDefined();
    for (const status of [
      "Only in the vendor list",
      "Only in LogicProof",
      "No one-to-one match",
      "Matched",
      "Out of scope",
    ]) {
      const group = within(section).getByRole("region", { name: new RegExp(status) });
      // The meaning for the reviewer follows each status heading.
      expect(group.querySelector("p.lp-prose")?.textContent?.length).toBeGreaterThan(20);
    }
    const binding = within(section).getByRole("region", {
      name: "How the change record binds this list",
    });
    expect(binding.querySelector(`[title="${"5".repeat(64)}"]`)).not.toBeNull();
    expect(binding.querySelector(`[title="${"a1".repeat(32)}"]`)).not.toBeNull();
    expect(binding.querySelector(`[title="${"b2".repeat(32)}"]`)).not.toBeNull();
    // Engine text is English on every page language.
    expect(within(section).getByText("seen, not listed").getAttribute("lang")).toBe("en");
  });

  it("warns at the top of the page and moves focus to the reconciliation", async () => {
    showAnalysis(withRecon());
    const show = await screen.findByRole("button", { name: "Show the reconciliation" });
    // jsdom has no layout; scrolling is a no-op there.
    Element.prototype.scrollIntoView = vi.fn();
    fireEvent.click(show);
    await waitFor(() =>
      expect(document.activeElement?.textContent).toBe("Reconciliation with the vendor compare"),
    );
  });

  it("says so when the analysis ran without a list", async () => {
    showAnalysis(analysisDetail());
    expect(
      await screen.findByRole("heading", { name: "Reconciliation with the vendor compare" }),
    ).toBeDefined();
    expect(screen.queryByRole("button", { name: "Show the reconciliation" })).toBeNull();
  });
});

describe("approval card (ADR-0032)", () => {
  it("shows the administrators in control of each account", async () => {
    const base = analysisDetail();
    const ada = { actor_id: "person-00000000000000aa", display_name: "Ada Admin" };
    showAnalysis(
      analysisDetail({
        summary: { ...base.summary, status: "approved" },
        approval: {
          approver: { actor_id: "person-2", display_name: "Rita Reviewer" },
          role: "safety-approver",
          at: "2026-12-16T10:00:00Z",
          reason: "Evidence path checked; VT-03 planned.",
          record_hash: base.record_hash,
          record_sha256: "9".repeat(64),
          key_id: "8".repeat(64),
          policy: "lp.four-eyes.default@1",
          author_account: {
            created_by: ada,
            password_set_by: ada,
            roles_granted_by: ada,
            controlled_by: [ada, { actor_id: "person-3", display_name: "Bo Backup" }],
          },
          approver_account: {
            created_by: ada,
            password_set_by: null,
            roles_granted_by: ada,
            controlled_by: [],
          },
        },
      }),
    );
    expect(
      await screen.findByText(/administrators in control: Ada Admin, Bo Backup/),
    ).toBeDefined();
    expect(screen.getByText(/administrators in control: none recorded/)).toBeDefined();
  });
});

const ADMIN: UserInfo = {
  actor_id: "person-00000000000000aa",
  username: "admin",
  display_name: "Ada Admin",
  admin: true,
};
const BO: UserInfo = {
  actor_id: "person-00000000000000b0",
  username: "bo",
  display_name: "Bo Backup",
  admin: true,
};
const RITA: UserInfo = {
  actor_id: "person-00000000000000bb",
  username: "rita",
  display_name: "Rita Reviewer",
  admin: false,
};

function showUsers(
  me: UserInfo,
  users: UserInfo[],
  routes: Record<string, { status: number; body?: unknown }>,
) {
  const stub = fetchStub({ "GET /api/v1/users": { status: 200, body: users }, ...routes });
  vi.stubGlobal("fetch", vi.fn(stub.impl));
  render(
    <LocalizationProvider l10n={createLocalization("en")}>
      <AdminUsersPage me={me} twoAdminRule={true} />
    </LocalizationProvider>,
  );
  return stub;
}

describe("two-admin rule on the users page (ADR-0032)", () => {
  it("records a request and says a second administrator must confirm", async () => {
    showUsers(ADMIN, [ADMIN, BO, RITA], {
      "PUT /api/v1/users/rita": {
        status: 202,
        body: { ...RITA, admin_requested_by: ADMIN.actor_id },
      },
    });
    await screen.findByRole("cell", { name: "Rita Reviewer" });
    expect(screen.getByText(/The two-admin rule is on/)).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Make administrator: rita" }));
    expect(await screen.findByText(/Administrator rights for rita requested\./)).toBeDefined();
  });

  it("lists pending requests and lets another administrator confirm", async () => {
    const pending = { ...RITA, admin_requested_by: ADMIN.actor_id };
    const stub = showUsers(BO, [ADMIN, BO, pending], {
      "PUT /api/v1/users/rita": { status: 200, body: { ...RITA, admin: true } },
    });
    const section = (
      await screen.findByRole("heading", { name: "Waiting for a second administrator (1)" })
    ).closest("section") as HTMLElement;
    expect(
      within(section).getByText(
        "Rita Reviewer (rita): administrator rights requested by Ada Admin",
      ),
    ).toBeDefined();
    expect(
      screen.getByRole("cell", { name: /requested by Ada Admin, waiting for a second/ }),
    ).toBeDefined();
    fireEvent.click(within(section).getByRole("button", { name: "Confirm administrator: rita" }));
    expect(await screen.findByText(/Administrator rights for rita confirmed\./)).toBeDefined();
    expect(stub.calls.find((c) => c.method === "PUT")?.body).toEqual({ admin: true });
  });

  it("offers the requester no confirm button", async () => {
    showUsers(ADMIN, [ADMIN, BO, { ...RITA, admin_requested_by: ADMIN.actor_id }], {});
    await screen.findByRole("cell", { name: "Rita Reviewer" });
    expect(screen.queryByRole("button", { name: "Confirm administrator: rita" })).toBeNull();
    expect(screen.getAllByText("You asked; another administrator must confirm.").length).toBe(2);
  });
});

describe("session idle warning (WCAG 2.2.1)", () => {
  it("warns before the idle timeout and renews the session on request", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
    const stub = fetchStub({ "GET /api/v1/session": { status: 200, body: {} } });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    render(
      <LocalizationProvider l10n={createLocalization("en")}>
        <IdleWarning idleSecs={300} />
      </LocalizationProvider>,
    );
    expect(screen.queryByRole("alert")).toBeNull();
    act(() => {
      vi.advanceTimersByTime(200_000);
    });
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain("Your session ends in about 2 minutes");
    fireEvent.click(within(alert).getByRole("button", { name: "Stay signed in" }));
    vi.useRealTimers();
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(stub.calls.some((c) => c.url === "/api/v1/session")).toBe(true);
  });
});

describe("approval form errors (WCAG 3.3.1, 3.3.3)", () => {
  it("marks the fields, links to them and focuses the summary", async () => {
    const base = analysisDetail();
    showAnalysis(
      analysisDetail({
        actions: {
          ...base.actions,
          approve: { allowed: true, reason: null },
          reject: { allowed: true, reason: null },
          needs_analysis: { allowed: true, reason: null },
        },
      }),
    );
    const approve = await screen.findByRole("button", { name: "Approve impact analysis" });
    fireEvent.click(approve);
    const summary = await screen.findByRole("alert");
    await waitFor(() => expect(document.activeElement).toBe(summary));
    const links = within(summary).getAllByRole("link");
    expect(links.length).toBe(3);
    fireEvent.click(links[0] as HTMLElement);
    const reason = document.activeElement as HTMLElement;
    expect(reason.tagName).toBe("TEXTAREA");
    expect(reason.getAttribute("aria-invalid")).toBe("true");
    expect(document.querySelectorAll('[aria-invalid="true"]').length).toBe(3);
    // A hidden username field lets password managers fill the re-authentication (3.3.8).
    const user = document.querySelector('input[autocomplete="username"]');
    expect((user as HTMLInputElement | null)?.value).toBe("rita");
  });
});
