import { LocalizationProvider } from "@fluent/react";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setCsrfToken } from "../api/client";
import type { Assignment, ReleasesView, SerialView } from "../api/releases";
import { createLocalization, type Locale } from "../i18n";
import { href, parseHash } from "../router";
import { fetchStub } from "../test/fixtures";
import { ReleasesPage } from "./ReleasesPage";
import { SerialTimelinePage } from "./SerialTimelinePage";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const MAX = { actor_id: "person-0000000000000005", display_name: "Max Release" };
const RITA = { actor_id: "person-0000000000000004", display_name: "Rita Reviewer" };

function view(over: Partial<ReleasesView> = {}): ReleasesView {
  return {
    releases: [
      {
        id: "rel-1",
        label: "2.3",
        released_at: "2026-12-16T09:30:00Z",
        released_by: MAX,
        language: "en",
        retention_years: 10,
        retention_until: "2036-12-16",
        changes: [{ analysis_id: "CA-0001", title: "Release AND to OR" }],
        pack_id: "lp-pack-0123456789abcdef0123",
        manifest_sha256: "c".repeat(64),
        serials: ["P-0098", "P-0099"],
        signatures: [
          {
            name: "F-collective signature",
            value: "0x1A2B3C4D",
            source: "printout",
            confirmed_by: MAX,
          },
        ],
        archived_at: null,
      },
    ],
    candidates: [
      {
        analysis_id: "CA-0002",
        title: "Revert",
        approved: true,
        suggested_tests: [{ id: "VT-03", title: "Two-hand release test" }],
        tests: null,
        released_in: null,
      },
    ],
    can_release: true,
    can_record_tests: true,
    default_retention_years: 10,
    ...over,
  };
}

const SERIALS: Assignment[] = [
  { serial: "P-0098", release_id: "rel-1", release_label: "2.3", date: "2026-12-17" },
  { serial: "A/7", release_id: "rel-1", release_label: "2.3", date: "2026-12-17" },
];

function setup(
  routes: Record<string, { status: number; body?: unknown }> = {},
  locale: Locale = "en",
  v: ReleasesView = view(),
) {
  const all: Record<string, { status: number; body?: unknown }> = {
    "GET /api/v1/projects/P-0001/releases": { status: 200, body: v },
    "GET /api/v1/projects/P-0001/serials": { status: 200, body: SERIALS },
    ...routes,
  };
  const stub = fetchStub(all);
  vi.stubGlobal("fetch", vi.fn(stub.impl));
  setCsrfToken("csrf-test-token");
  render(
    <LocalizationProvider l10n={createLocalization(locale)}>
      <ReleasesPage pid="P-0001" />
    </LocalizationProvider>,
  );
  return { stub, all };
}

function problem(status: number, code: string, violations: string[] = []) {
  return { status, body: { type: "x", title: "x", status, code, detail: "", violations } };
}

describe("ReleasesPage", () => {
  it("lists releases, waiting changes and serial numbers in captioned tables", async () => {
    setup();
    const releases = await screen.findByRole("table", { name: "Releases of this project" });
    const cells = within(releases).getAllByRole("cell");
    expect(cells.some((c) => c.textContent === "2036-12-16 (10)")).toBe(true);
    const link = within(releases).getByRole("link", {
      name: "Download pack lp-pack-0123456789abcdef0123 (.tar)",
    });
    expect(link.getAttribute("href")).toBe("/api/v1/projects/P-0001/releases/rel-1/pack");
    const waiting = screen.getByRole("table", {
      name: "Approved changes and their recorded tests",
    });
    expect(within(waiting).getByText("Not recorded")).toBeDefined();
    const serials = screen.getByRole("table", { name: "Serial numbers and the release in force" });
    // A serial with a slash stays one path segment.
    expect(within(serials).getByRole("link", { name: "A/7" }).getAttribute("href")).toBe(
      "#/projects/P-0001/serials/A%2F7",
    );
    // No banned claims; the PDF limitation is stated.
    expect(document.body.textContent).toMatch(/PDF output is not available/);
    expect(document.body.textContent).not.toMatch(/certif|guarantee|compliant/i);
  });

  it("lists every missing item when a release is refused (FR-062)", async () => {
    const { stub } = setup({
      "POST /api/v1/projects/P-0001/releases": problem(409, "release.preconditions", [
        "change CA-0002: no recorded tests (record the test results after approval)",
        "label: 1 to 200 printable characters",
      ]),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Create release" }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("The release was not created");
    expect(within(alert).getAllByRole("listitem")).toHaveLength(2);
    expect(alert.textContent).toContain("no recorded tests");
    const post = stub.calls.find((c) => c.method === "POST");
    expect(post?.headers["X-CSRF-Token"]).toBe("csrf-test-token");
    expect(post?.body).toMatchObject({
      analyses: ["CA-0002"],
      retention_years: 10,
      language: "en",
      export_method: "user-export",
    });
  });

  it("records test results with a labelled control per test", async () => {
    const { stub } = setup({
      "PUT /api/v1/projects/P-0001/analyses/CA-0002/tests": {
        status: 200,
        body: {
          recorded_by: RITA,
          recorded_at: "2026-12-16T10:00:00Z",
          acceptance_confirmed: true,
          tests: [],
        },
      },
    });
    const ref = await screen.findByRole("textbox", {
      name: "Where the result is documented VT-03 Two-hand release test",
    });
    fireEvent.change(ref, { target: { value: "TR-118 p. 4" } });
    fireEvent.change(screen.getByRole("combobox", { name: "Result VT-03 Two-hand release test" }), {
      target: { value: "not-run" },
    });
    fireEvent.change(
      screen.getByRole("textbox", {
        name: "Note (required when not run) VT-03 Two-hand release test",
      }),
      { target: { value: "Function not used on this machine." } },
    );
    fireEvent.click(screen.getByRole("checkbox", { name: /acceptance steps/ }));
    fireEvent.click(screen.getByRole("button", { name: "Save test results" }));
    await waitFor(() => expect(screen.getByText("Test results saved for CA-0002.")).toBeDefined());
    const put = stub.calls.find((c) => c.method === "PUT");
    expect(put?.body).toEqual({
      acceptance_confirmed: true,
      tests: [
        {
          test_id: "VT-03",
          outcome: "not-run",
          reference: "TR-118 p. 4",
          note: "Function not used on this machine.",
        },
      ],
    });
  });

  it("asks for a reason before moving a serial number (FR-064)", async () => {
    const path = "POST /api/v1/projects/P-0001/releases/rel-1/serials";
    const { stub, all } = setup({
      [path]: problem(409, "serial.reason-required", ["P-0099: rel-0"]),
    });
    fireEvent.change(await screen.findByRole("textbox", { name: "Serial numbers (required)" }), {
      target: { value: "P-0099" },
    });
    fireEvent.change(screen.getByRole("textbox", { name: /Upload or commissioning date/ }), {
      target: { value: "2026-12-18" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Assign" }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("P-0099: rel-0");
    const reason = screen.getByRole("textbox", {
      name: "Reason for moving serial numbers from another release (required)",
    });
    expect(reason.getAttribute("aria-invalid")).toBe("true");
    expect(document.activeElement).toBe(reason);
    all[path] = { status: 200, body: { assigned: ["P-0099"], moved: [] } };
    fireEvent.change(reason, { target: { value: "Machine updated on site to 2.3." } });
    fireEvent.click(screen.getByRole("button", { name: "Assign" }));
    await waitFor(() => expect(screen.getByText("1 serial numbers assigned.")).toBeDefined());
    const posts = stub.calls.filter((c) => c.method === "POST");
    expect(posts[1]?.body).toEqual({
      serials: "P-0099",
      date: "2026-12-18",
      reason: "Machine updated on site to 2.3.",
    });
  });

  it("hides the forms from people without the role and works in German", async () => {
    setup({}, "de", view({ can_release: false, can_record_tests: false }));
    expect(await screen.findByRole("table", { name: "Releases dieses Projekts" })).toBeDefined();
    expect(screen.queryByRole("button", { name: "Release anlegen" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Testergebnisse speichern" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Zuordnen" })).toBeNull();
  });
});

describe("SerialTimelinePage", () => {
  const timeline: SerialView = {
    serial: "P-0099",
    timeline: [
      {
        seq: 30,
        release_id: "rel-1",
        release_label: "2.3",
        date: "2026-12-17",
        at: "2026-12-16T09:30:00Z",
        by: MAX,
        reason: null,
        current: false,
        moved_from: null,
      },
      {
        seq: 41,
        release_id: "rel-2",
        release_label: "2.4",
        date: "2026-12-18",
        at: "2026-12-17T09:30:00Z",
        by: MAX,
        reason: "Machine updated on site.",
        current: true,
        moved_from: "rel-1",
      },
    ],
  };

  function show(locale: Locale, status = 200) {
    const stub = fetchStub({
      "GET /api/v1/projects/P-0001/serials/P-0099":
        status === 200 ? { status, body: timeline } : problem(status, "serial.not-found"),
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    render(
      <LocalizationProvider l10n={createLocalization(locale)}>
        <SerialTimelinePage pid="P-0001" serial="P-0099" />
      </LocalizationProvider>,
    );
  }

  it("shows every assignment with its state as text", async () => {
    show("en");
    const table = await screen.findByRole("table", {
      name: "Release history of this serial number",
    });
    const rows = within(table).getAllByRole("row");
    expect(rows).toHaveLength(3);
    expect(rows[1]?.textContent).toContain("Earlier");
    expect(rows[2]?.textContent).toContain("In force");
    expect(rows[2]?.textContent).toContain("moved from rel-1");
    expect(rows[2]?.textContent).toContain("Machine updated on site.");
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("Serial number P-0099");
  });

  it("works in German and reports an unknown serial", async () => {
    show("de", 404);
    expect((await screen.findByRole("alert")).textContent).toContain(
      "Diese Seriennummer wurde in diesem Projekt nie zugeordnet.",
    );
  });
});

describe("release routes", () => {
  it("parses and builds the Releases and Serial routes", () => {
    expect(parseHash("#/projects/P-0001/releases")).toEqual({ name: "releases", pid: "P-0001" });
    expect(parseHash("#/projects/P-0001/serials/A%2F7")).toEqual({
      name: "serial",
      pid: "P-0001",
      serial: "A/7",
    });
    expect(href({ name: "serial", pid: "P-0001", serial: "A/7" })).toBe(
      "#/projects/P-0001/serials/A%2F7",
    );
    expect(parseHash("#/projects/P-0001/serials/%3Cscript%3E").name).toBe("not-found");
    expect(parseHash("#/projects/P-0001/serials/%E0%A4%A").name).toBe("not-found");
  });
});
