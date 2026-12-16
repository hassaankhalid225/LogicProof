import { LocalizationProvider } from "@fluent/react";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AnalysisDetail, AnalysisSandbox, NotificationList } from "../api/types";
import { createLocalization, type Locale } from "../i18n";
import { AnalysisPage } from "../pages/AnalysisPage";
import { analysisWithFindings, analysisWithRuleFinding, fetchStub, RC03 } from "../test/fixtures";
import { Notifications } from "./Notifications";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const R1 = `f-${"a1".repeat(32)}`;
const SF3 = `f-${"b2".repeat(32)}`;
const PATH = "/api/v1/projects/P-0001/analyses/CA-0001";

function problem(status: number, code: string, extra: Record<string, unknown> = {}) {
  return { status, body: { type: "about:blank", title: "", status, code, detail: "", ...extra } };
}

function setup(
  detail: AnalysisDetail,
  routes: Record<string, { status: number; body?: unknown }> = {},
  locale: Locale = "en",
) {
  const stub = fetchStub({
    [`GET ${PATH}`]: { status: 200, body: detail },
    "GET /api/v1/projects/P-0001": {
      status: 200,
      body: {
        id: "P-0001",
        name: "Press line",
        my_roles: ["author"],
        members: [],
        analyses: [],
        can_create_analysis: true,
        input_root_label: "inputs",
      },
    },
    ...routes,
  });
  vi.stubGlobal("fetch", vi.fn(stub.impl));
  render(
    <LocalizationProvider l10n={createLocalization(locale)}>
      <AnalysisPage pid="P-0001" aid="CA-0001" username="eng" />
    </LocalizationProvider>,
  );
  return stub;
}

async function card(subject: string): Promise<HTMLElement> {
  const section = (
    await screen.findByRole("heading", { level: 3, name: /Findings and dispositions/ })
  ).closest("section") as HTMLElement;
  const h = within(section).getByRole("heading", { level: 4, name: new RegExp(subject) });
  const article = h.closest("article");
  if (article === null) throw new Error("no card");
  return article;
}

describe("Findings and dispositions (ADR-0034)", () => {
  it("shows N of M findings dispositioned and what is still open", async () => {
    setup(analysisWithFindings());
    const section = (
      await screen.findByRole("heading", { level: 3, name: "Findings and dispositions" })
    ).closest("section") as HTMLElement;
    expect(within(section).getByText("1 of 2 findings dispositioned")).toBeDefined();
    expect(
      within(section).getByText(/One blocking finding still needs a disposition/),
    ).toBeDefined();
    // The review panel shows the same progress with a link to the open finding.
    const review = screen.getByRole("complementary", { name: "Review and evidence" });
    expect(within(review).getByText("1 of 2 findings dispositioned")).toBeDefined();
    expect(within(review).getByRole("link", { name: "Go to the findings" })).toBeDefined();
    const sf = await card("SF-03");
    expect(
      within(sf).getByText(/Change confirmed, recorded by Erik Engineer \(Author\)/),
    ).toBeDefined();
    const r1 = await card("FB_Ghost");
    expect(within(r1).getByText("No disposition yet.")).toBeDefined();
    // R1 cannot be confirmed: only the kinds the server allows are offered.
    expect(within(r1).queryByRole("radio", { name: /Change confirmed/ })).toBeNull();
    expect(within(r1).getByRole("radio", { name: /Not relevant/ })).toBeDefined();
  });

  it("records a disposition with a justification", async () => {
    const after = analysisWithFindings();
    const stub = setup(analysisWithFindings(), {
      [`PUT ${PATH}/findings/${R1}/disposition`]: { status: 200, body: after },
    });
    const r1 = await card("FB_Ghost");
    fireEvent.click(within(r1).getByRole("radio", { name: /Product defect/ }));
    const text = within(r1).getByRole("textbox", { name: /Justification \(required\)/ });
    fireEvent.change(text, {
      target: { value: "The vendor compare lists FB_Ghost and the export shows the change." },
    });
    fireEvent.click(within(r1).getByRole("button", { name: "Record disposition" }));
    expect(await within(r1).findByText("Disposition recorded for FB_Ghost.")).toBeDefined();
    const put = stub.calls.find((c) => c.method === "PUT");
    expect(put?.url).toBe(`${PATH}/findings/${R1}/disposition`);
    expect(put?.body).toEqual({
      kind: "product-defect",
      justification: "The vendor compare lists FB_Ghost and the export shows the change.",
    });
    expect(put?.headers["X-CSRF-Token"]).toBeDefined();
  });

  it("identifies errors in text and marks the field", async () => {
    const stub = setup(analysisWithFindings(), {
      [`PUT ${PATH}/findings/${R1}/disposition`]: problem(422, "workflow.invalid", {
        violations: ["justification.sentence"],
      }),
    });
    const r1 = await card("FB_Ghost");
    const save = within(r1).getByRole("button", { name: "Record disposition" });
    // Nothing chosen: the group says so, no request.
    fireEvent.click(save);
    expect(await within(r1).findByText("Choose a disposition.")).toBeDefined();
    expect(stub.calls.filter((c) => c.method === "PUT")).toHaveLength(0);
    // Required justification missing: refused locally.
    fireEvent.click(within(r1).getByRole("radio", { name: /Not relevant/ }));
    fireEvent.click(save);
    expect(
      await within(r1).findByText("Enter a justification for this disposition."),
    ).toBeDefined();
    const text = within(r1).getByRole("textbox", { name: /Justification/ });
    expect(text.getAttribute("aria-invalid")).toBe("true");
    // The server's sentence rule.
    fireEvent.change(text, { target: { value: "ok" } });
    fireEvent.click(save);
    const msg = await within(r1).findByText(/at least one full sentence/);
    expect(text.getAttribute("aria-describedby")).toContain(msg.id);
    await waitFor(() => expect(document.activeElement).toBe(text));
  });

  it("offers candidate explanations without applying them", async () => {
    const stub = setup(analysisWithFindings());
    const r1 = await card("FB_Ghost");
    expect(
      within(r1).getByText(/2 candidate explanations \(suggested, never applied/),
    ).toBeDefined();
    fireEvent.click(
      within(r1).getByRole("button", {
        name: "Copy into the justification: candidate explanation 1 for FB_Ghost",
      }),
    );
    const text = within(r1).getByRole("textbox", { name: /Justification/ }) as HTMLTextAreaElement;
    expect(text.value).toBe("The export is incomplete.");
    // Copying is not a disposition: nothing is sent until the user records one.
    expect(stub.calls.filter((c) => c.method !== "GET")).toHaveLength(0);
    expect(within(r1).getByText("No disposition yet.")).toBeDefined();
  });

  it("shows comments as plain text and adds one", async () => {
    const stub = setup(analysisWithFindings(), {
      [`POST ${PATH}/findings/${SF3}/comments`]: { status: 200, body: analysisWithFindings() },
    });
    const r1 = await card("FB_Ghost");
    const comment = within(r1).getByText(/Line one/);
    // Markup in a comment is text, never HTML.
    expect(comment.textContent).toBe("Line one <b>not bold</b>\nline two @rita");
    expect(comment.querySelector("b")).toBeNull();
    expect(within(r1).getByText("Mentioned: Rita Reviewer")).toBeDefined();
    const sf = await card("SF-03");
    expect(within(sf).getByText("No comments yet.")).toBeDefined();
    const box = within(sf).getByRole("textbox", { name: "Comment on SF-03" });
    fireEvent.click(within(sf).getByRole("button", { name: "Add comment" }));
    expect(await within(sf).findByText("Enter a comment.")).toBeDefined();
    expect(box.getAttribute("aria-invalid")).toBe("true");
    fireEvent.change(box, { target: { value: "@rita please check the timer." } });
    fireEvent.click(within(sf).getByRole("button", { name: "Add comment" }));
    expect(await within(sf).findByText("Comment added.")).toBeDefined();
    const post = stub.calls.find((c) => c.method === "POST");
    expect(post?.body).toEqual({ text: "@rita please check the timer." });
  });

  it("hides the forms when the server does not allow them", async () => {
    const base = analysisWithFindings();
    setup(
      analysisWithFindings({
        actions: {
          ...base.actions,
          disposition: { allowed: false, reason: "rbac.role" },
          comment: { allowed: false, reason: "rbac.role" },
        },
      }),
    );
    const r1 = await card("FB_Ghost");
    expect(within(r1).queryByRole("radio")).toBeNull();
    expect(within(r1).queryByRole("textbox")).toBeNull();
    // Candidates are still shown, read-only.
    expect(within(r1).getByText("The export is incomplete.")).toBeDefined();
    expect(
      screen.getByText(/You cannot record dispositions here: Your roles in this project/),
    ).toBeDefined();
  });

  it("lists the open findings when submission is refused", async () => {
    const base = analysisWithFindings();
    setup(
      analysisWithFindings({
        actions: { ...base.actions, submit: { allowed: true, reason: null } },
      }),
      {
        [`POST ${PATH}/decisions`]: problem(409, "disposition.missing", { findings: [R1] }),
      },
    );
    fireEvent.click(await screen.findByRole("button", { name: "Send to review" }));
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText(/Some blocking findings have no disposition yet/)).toBeDefined();
    const link = within(alert).getByRole("link", { name: "Vendor compare difference: FB_Ghost" });
    fireEvent.click(link);
    expect(document.activeElement?.id).toBe(`finding-${R1}`);
  });

  it("sends the disposition list the approver saw with the approval", async () => {
    const base = analysisWithFindings();
    const detail = analysisWithFindings({
      summary: { ...base.summary, status: "in-review" },
      actions: { ...base.actions, approve: { allowed: true, reason: null } },
      findings_status: {
        ...(base.findings_status as NonNullable<AnalysisDetail["findings_status"]>),
        dispositioned: 2,
        open_blocking: [],
      },
    });
    const stub = setup(detail, {
      [`POST ${PATH}/decisions`]: problem(409, "dispositions.changed"),
    });
    fireEvent.change(await screen.findByRole("textbox", { name: /^Reason/ }), {
      target: { value: "Evidence checked, VT-03 planned." },
    });
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.change(screen.getByLabelText(/Your password/), { target: { value: "pw" } });
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    expect(
      await screen.findByText(/The dispositions changed after you loaded the page/),
    ).toBeDefined();
    const post = stub.calls.find((c) => c.method === "POST");
    expect(post?.body).toMatchObject({ action: "approve", dispositions_sha256: "5".repeat(64) });
    expect(screen.getAllByText("Every blocking finding has a disposition.")).toHaveLength(2);
  });

  it("shows withdrawn approvals and the approval/3 binding", async () => {
    const base = analysisWithFindings();
    const approval = {
      approver: { actor_id: "person-2", display_name: "Rita Reviewer" },
      role: "safety-approver" as const,
      at: "2026-12-16T10:00:00Z",
      reason: "Evidence path checked; VT-03 planned.",
      record_hash: base.record_hash,
      record_sha256: "9".repeat(64),
      key_id: "8".repeat(64),
      policy: "lp.four-eyes.default@1",
      approval_sha256: "7".repeat(64),
      statement_version: 3,
      dispositions_sha256: "6".repeat(64),
    };
    setup(
      analysisWithFindings({
        summary: { ...base.summary, status: "approved" },
        approval,
        superseded_approvals: [
          {
            ...approval,
            at: "2026-12-16T09:50:00Z",
            invalidated: {
              at: "2026-12-16T09:55:00Z",
              by: { actor_id: "person-2", display_name: "Rita Reviewer" },
              change: "disposition",
              finding_id: R1,
              audit_seq: 20,
            },
          },
        ],
        history: [
          {
            at: "2026-12-16T09:55:00Z",
            actor: { actor_id: "person-2", display_name: "Rita Reviewer" },
            action: "invalidated",
            role: "safety-approver",
            status: "in-review",
            reason: "R1 FB_Ghost: not-relevant -> product-defect",
            audit_seq: 20,
          },
        ],
      }),
    );
    expect(await screen.findByText("logicproof.approval/3")).toBeDefined();
    expect(screen.getByText("Dispositions bound")).toBeDefined();
    expect(screen.getByRole("heading", { name: "Withdrawn approvals" })).toBeDefined();
    expect(screen.getByText(/Withdrawn at 2026-12-16 09:55:00 UTC by Rita Reviewer/)).toBeDefined();
    expect(screen.getByText("Approval withdrawn")).toBeDefined();
    // Changing a disposition now withdraws the approval: the page says so first.
    expect(screen.getByText(/Changing a disposition withdraws the approval/)).toBeDefined();
  });

  it("speaks German", async () => {
    setup(analysisWithFindings(), {}, "de");
    expect(await screen.findByRole("heading", { name: "Befunde und Bewertungen" })).toBeDefined();
    expect(screen.getAllByText("1 von 2 Befunden bewertet").length).toBeGreaterThan(0);
    expect(screen.getAllByRole("radio", { name: /Produktfehler/ }).length).toBe(2);
  });
});

describe("Sandbox report (ADR-0033 decision 2)", () => {
  const sandbox = (matches: boolean, enforced: boolean): AnalysisSandbox => ({
    job: {
      platform: "linux",
      mode: "required",
      enforced,
      layers: [
        { name: "rlimits", state: "enforced" },
        { name: "seccomp", state: enforced ? "enforced" : "unavailable" },
      ],
      gaps: enforced ? [] : ["seccomp: unavailable"],
    },
    server_probe: {
      platform: "linux",
      mode: "required",
      enforced: true,
      layers: [],
      gaps: [],
    },
    server_probe_at: "2026-12-16T08:00:00Z",
    matches_probe: matches,
    self_attested: true,
  });

  it("says the report is self-attested and whether it matches the probe", async () => {
    setup(analysisWithFindings({ sandbox: sandbox(true, true) }));
    const s = await screen.findByTestId("sandbox");
    expect(within(s).getByText(/every core layer reported as enforced/)).toBeDefined();
    expect(within(s).getByText(/Self-attested by the analyzer/)).toBeDefined();
    expect(
      within(s).getByText(/Same layers and states as the server's own sandbox probe/),
    ).toBeDefined();
  });

  it("flags a degraded sandbox that differs from the probe", async () => {
    setup(analysisWithFindings({ sandbox: sandbox(false, false) }));
    const s = await screen.findByTestId("sandbox");
    expect(within(s).getByText(/reported as degraded \(seccomp: unavailable\)/)).toBeDefined();
    expect(within(s).getByText(/Differs from the server's own sandbox probe/)).toBeDefined();
  });
});

describe("Notifications (FR-056)", () => {
  const list = (read: boolean): NotificationList => ({
    unread: read ? 0 : 1,
    items: [
      {
        id: 1,
        kind: "mention",
        at: "2026-12-16T09:40:00Z",
        by: { actor_id: "person-1", display_name: "Erik Engineer" },
        project_id: "P-0001",
        analysis_id: "CA-0001",
        finding_id: R1,
        excerpt: "@rita <i>please</i> check FB_Ghost",
        read,
      },
    ],
  });

  it("shows the unread count, lists mentions as text and marks them read", async () => {
    const stub = fetchStub({
      "GET /api/v1/notifications": { status: 200, body: list(false) },
      "POST /api/v1/notifications/read": { status: 200, body: list(true) },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    render(
      <LocalizationProvider l10n={createLocalization("en")}>
        <Notifications routeKey="#/dashboard" />
      </LocalizationProvider>,
    );
    const button = await screen.findByRole("button", { name: "Notifications, 1 unread" });
    expect(button.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(button);
    expect(button.getAttribute("aria-expanded")).toBe("true");
    const panel = screen.getByRole("region", { name: "Notifications" });
    expect(
      within(panel).getByText(/Erik Engineer mentioned you in a comment on CA-0001/),
    ).toBeDefined();
    const excerpt = within(panel).getByText(/please/);
    expect(excerpt.textContent).toBe("@rita <i>please</i> check FB_Ghost");
    expect(within(panel).getByRole("link", { name: "Open CA-0001" }).getAttribute("href")).toBe(
      "#/projects/P-0001/analyses/CA-0001",
    );
    fireEvent.click(within(panel).getByRole("button", { name: "Mark all as read" }));
    expect(await screen.findByRole("button", { name: "Notifications" })).toBeDefined();
    const post = stub.calls.find((c) => c.method === "POST");
    expect(post?.body).toEqual({ all: true });
    // Escape closes the panel and returns focus to the button.
    fireEvent.keyDown(screen.getByRole("region", { name: "Notifications" }), { key: "Escape" });
    expect(screen.queryByRole("region", { name: "Notifications" })).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Notifications" }));
  });

  it("shows nothing when the server has no notifications endpoint", async () => {
    const stub = fetchStub({});
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    const { container } = render(
      <LocalizationProvider l10n={createLocalization("en")}>
        <Notifications routeKey="#/dashboard" />
      </LocalizationProvider>,
    );
    await waitFor(() => expect(stub.calls.length).toBe(1));
    expect(container.textContent).toBe("");
  });
});

describe("Rule findings in review (ADR-0038)", () => {
  it("shows the rule finding with severity, location, message and evidence path", async () => {
    setup(analysisWithRuleFinding());
    const c = await card("SafeData");
    expect(
      within(c).getByText("Safety output or safety data written outside the safety program"),
    ).toBeDefined();
    expect(
      within(c).getByText(
        '"SafeData".release is written by standard code (Line), outside the safety program.',
      ),
    ).toBeDefined();
    // Severity as glyph plus text, never colour alone.
    expect(within(c).getByText("High")).toBeDefined();
    expect(within(c).getByText("RF-7c851d3e81238956")).toBeDefined();
    expect(within(c).getByText("F-DB member (ProgrammingLanguage F_DB)")).toBeDefined();
    // The engine's English text (as hashed) stays visible and marked as English.
    const engine = within(c).getByText(
      '"SafeData".release is written by standard code (Line), outside the safety program',
    );
    expect(engine.getAttribute("lang")).toBe("en");
    // The evidence path is a labelled ordered list.
    const path = within(c).getByRole("group", { name: /Evidence path from "SafeData".release/ });
    expect(within(path).getAllByRole("listitem")).toHaveLength(2);
  });

  it("shows every rule's check status, so not checked is never hidden", async () => {
    setup(analysisWithRuleFinding());
    const table = await screen.findByRole("table", { name: /Check status per rule/ });
    const rows = within(table).getAllByRole("row");
    expect(rows).toHaveLength(5);
    const rc01 = within(table).getByRole("rowheader", { name: /RC-01/ }).closest("tr");
    expect(within(rc01 as HTMLElement).getByText("Not checked")).toBeDefined();
    expect(within(rc01 as HTMLElement).getByText(/no writability facts/)).toBeDefined();
    const rc04 = within(table).getByRole("rowheader", { name: /RC-04/ }).closest("tr");
    expect(within(rc04 as HTMLElement).getByText("Partly checked")).toBeDefined();
    expect(within(rc04 as HTMLElement).getByText("T_Guard.PT")).toBeDefined();
    expect(screen.getByText(/2 rules were not fully checked/)).toBeDefined();
  });

  it("offers accepted deviation and needs a sentence for it", async () => {
    const stub = setup(analysisWithRuleFinding(), {
      [`PUT ${PATH}/findings/${RC03}/disposition`]: {
        status: 200,
        body: analysisWithRuleFinding(),
      },
    });
    const c = await card("SafeData");
    const radio = within(c).getByRole("radio", { name: /Accepted deviation/ });
    expect(within(c).queryByRole("radio", { name: /^Change confirmed/ })).toBeNull();
    fireEvent.click(radio);
    expect(within(c).getByLabelText(/Justification \(required\)/)).toBeDefined();
    fireEvent.click(within(c).getByRole("button", { name: "Record disposition" }));
    expect(await within(c).findByText("Enter a justification for this disposition.")).toBeDefined();
    expect(stub.calls.some((x) => x.method === "PUT")).toBe(false);
    fireEvent.change(within(c).getByLabelText(/Justification/), {
      target: { value: "The release bit is set by the standard sequence by design." },
    });
    fireEvent.click(within(c).getByRole("button", { name: "Record disposition" }));
    await waitFor(() => expect(stub.calls.some((x) => x.method === "PUT")).toBe(true));
    const put = stub.calls.find((x) => x.method === "PUT");
    expect(put?.body).toEqual({
      kind: "confirmed",
      justification: "The release bit is set by the standard sequence by design.",
    });
  });

  it("maps the review terms and states the four-eyes policy per disposition", async () => {
    setup(analysisWithRuleFinding());
    expect(await screen.findByText("How these choices map to the review steps")).toBeDefined();
    expect(screen.getByText(/"Needs analysis" is not a disposition/)).toBeDefined();
    expect(
      screen.getByText(/the approver may not have recorded or last changed the disposition/),
    ).toBeDefined();
  });

  it("warns when the server runs another rule set, or the checks did not run", async () => {
    const base = analysisWithRuleFinding();
    setup(
      analysisWithRuleFinding({
        rule_set: { ...(base.rule_set as NonNullable<AnalysisDetail["rule_set"]>), current: false },
      }),
    );
    expect(
      await screen.findByText(/The server now runs another safety rule set than this analysis/),
    ).toBeDefined();
    cleanup();
    setup(analysisWithFindings({ rule_set: null }));
    expect(
      await screen.findByText(/The safety rule checks did not run for this analysis/),
    ).toBeDefined();
  });

  it("says why an approval was withdrawn after a rule-set change", async () => {
    const base = analysisWithRuleFinding();
    const approval = {
      approver: { actor_id: "person-2", display_name: "Rita Reviewer" },
      role: "safety-approver" as const,
      at: "2026-12-16T10:00:00Z",
      reason: "Evidence path checked; VT-03 planned.",
      record_hash: base.record_hash,
      record_sha256: "9".repeat(64),
      key_id: "8".repeat(64),
      policy: "lp.four-eyes.default@2",
      approval_sha256: "7".repeat(64),
      statement_version: 3,
      dispositions_sha256: "6".repeat(64),
      invalidated: {
        at: "2027-01-10T08:00:00Z",
        by: { actor_id: "lp-server", display_name: "lp-server" },
        change: "rule-set",
        finding_id: null,
        audit_seq: 41,
      },
    };
    setup(
      analysisWithRuleFinding({
        summary: { ...base.summary, status: "in-review" },
        superseded_approvals: [approval],
      }),
    );
    expect(
      await screen.findByText(
        /Withdrawn at 2027-01-10 08:00:00 UTC because the server now runs another safety rule set/,
      ),
    ).toBeDefined();
  });

  it("explains a four-eyes refusal per disposition", async () => {
    const base = analysisWithRuleFinding();
    setup(
      analysisWithRuleFinding({
        summary: { ...base.summary, status: "in-review" },
        actions: {
          ...base.actions,
          approve: { allowed: false, reason: "four-eyes.disposition" },
        },
      }),
    );
    expect(
      await screen.findByText(/you recorded or last changed the disposition of a blocking finding/),
    ).toBeDefined();
  });

  it("speaks German", async () => {
    setup(analysisWithRuleFinding(), {}, "de");
    const section = (
      await screen.findByRole("heading", { level: 3, name: "Befunde und Bewertungen" })
    ).closest("section") as HTMLElement;
    const c = within(section)
      .getByRole("heading", { level: 4, name: /SafeData/ })
      .closest("article") as HTMLElement;
    expect(within(c).getByRole("radio", { name: /Akzeptierte Abweichung/ })).toBeDefined();
    expect(within(c).getByText("Hoch")).toBeDefined();
    expect(
      within(c).getByText(
        '"SafeData".release wird vom Standardprogramm (Line) geschrieben, außerhalb des Sicherheitsprogramms.',
      ),
    ).toBeDefined();
    const table = screen.getByRole("table", { name: /Prüfstatus je Regel/ });
    expect(within(table).getByText("Nicht geprüft")).toBeDefined();
  });
});
