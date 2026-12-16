// Screenshot tour of every page (ADR-0049): 1440 and 390 CSS px, light and dark, English and
// German. Opt-in: it runs only with `LP_E2E_SCREENS=<folder>` and writes one full-page PNG per
// page, width, theme and language into that folder. It checks nothing; the journeys and the
// WCAG specs do. It creates its own accounts, project, analyses (approved, in review, draft), a
// comment with a mention, recorded tests, a release and serial numbers through the API.
//
// Language and theme are switched with the buttons in the top bar at 1440 px (they exist in
// every version of the shell), pages are opened by changing the hash (no reload), then the
// viewport is resized for the narrow shot.
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import {
  type APIRequestContext,
  expect,
  type Page,
  request as playwrightRequest,
  test,
} from "@playwright/test";
import { PASSWORD } from "./global-setup";

const OUT = process.env.LP_E2E_SCREENS;
test.skip(OUT === undefined, "screenshot tour: set LP_E2E_SCREENS=<folder>");
test.describe.configure({ mode: "serial" });
test.use({ deviceScaleFactor: 1 });

const env = (name: string): string => {
  const v = process.env[name];
  if (v === undefined) throw new Error(`${name} not set (global setup did not run)`);
  return v;
};

const OWN_PW = `${PASSWORD} (own)`;
type Session = { ctx: APIRequestContext; csrf: string };

async function login(username: string, password = PASSWORD): Promise<Session> {
  const ctx = await playwrightRequest.newContext({ baseURL: env("LP_E2E_BASE_URL") });
  const r = await ctx.post("/api/v1/session", { data: { username, password } });
  expect(r.status(), await r.text()).toBe(200);
  return { ctx, csrf: (await r.json()).csrf_token };
}

async function call(
  s: Session,
  method: "POST" | "PUT",
  path: string,
  data: unknown,
): Promise<{ status: number; body: unknown }> {
  const r = await s.ctx.fetch(`/api/v1${path}`, {
    method,
    data,
    headers: { "X-CSRF-Token": s.csrf },
  });
  const text = await r.text();
  return { status: r.status(), body: text === "" ? null : JSON.parse(text) };
}

const ids = { pid: "", approved: "", review: "", draft: "", release: "" };

type FindingRow = { id: string; allowed: string[]; justification_required: string[] };

async function analyse(eng: Session, title: string): Promise<string> {
  const started = await call(eng, "POST", `/projects/${ids.pid}/analyses`, {
    title,
    old_path: "press/old",
    new_path: "press/new",
    register_path: "press/register.json",
    hints_path: "press/hints.json",
    vendor_compare_path: "press/vc.json",
  });
  expect(started.status, JSON.stringify(started.body)).toBe(202);
  let job = started.body as { id: string; state: string; analysis_id: string | null };
  for (let i = 0; i < 600 && (job.state === "queued" || job.state === "running"); i += 1) {
    await new Promise((r) => setTimeout(r, 100));
    job = await (await eng.ctx.get(`/api/v1/projects/${ids.pid}/jobs/${job.id}`)).json();
  }
  expect(job.state, JSON.stringify(job)).toBe("done");
  return job.analysis_id ?? "";
}

async function disposeAll(eng: Session, aid: string): Promise<FindingRow[]> {
  const base = `/projects/${ids.pid}/analyses/${aid}`;
  const detail = await (await eng.ctx.get(`/api/v1${base}`)).json();
  const findings = detail.findings as FindingRow[];
  for (const f of findings) {
    const kind = f.allowed.includes("confirmed") ? "confirmed" : "not-relevant";
    const r = await call(
      eng,
      "PUT",
      `${base}/findings/${f.id}/disposition`,
      f.justification_required.includes(kind)
        ? { kind, justification: "Checked with the engineer against the evidence path." }
        : { kind },
    );
    expect(r.status, JSON.stringify(r.body)).toBe(200);
  }
  expect((await call(eng, "POST", `${base}/decisions`, { action: "submit" })).status).toBe(200);
  return findings;
}

test.beforeAll(async () => {
  const admin = await login("admin");
  const people = [
    ["scr-eng", "Ella Engineer", ["author"]],
    ["scr-app", "Arne Approver", ["safety-approver"]],
    ["scr-rev", "Rita Reviewer", ["safety-reviewer"]],
    ["scr-mgr", "Max Release", ["release-manager"]],
  ] as const;
  for (const [username, display_name] of people) {
    const r = await call(admin, "POST", "/users", {
      username,
      display_name,
      password: PASSWORD,
      admin: false,
    });
    expect(r.status, JSON.stringify(r.body)).toBe(201);
  }
  const p = await call(admin, "POST", "/projects", { name: "Press line P-100 (SYNTHETIC)" });
  expect(p.status).toBe(201);
  ids.pid = (p.body as { id: string }).id;
  for (const [u, , roles] of people) {
    expect((await call(admin, "PUT", `/projects/${ids.pid}/members/${u}`, { roles })).status).toBe(
      204,
    );
  }
  const app0 = await login("scr-app");
  expect(
    (
      await call(app0, "PUT", "/session/password", {
        current_password: PASSWORD,
        new_password: OWN_PW,
      })
    ).status,
  ).toBe(204);

  const eng = await login("scr-eng");
  ids.approved = await analyse(eng, "Release interlock AND to OR");
  await disposeAll(eng, ids.approved);
  ids.review = await analyse(eng, "Release interlock, second review");
  const findings = await disposeAll(eng, ids.review);
  const first = findings[0];
  if (first !== undefined) {
    const c = await call(
      eng,
      "POST",
      `/projects/${ids.pid}/analyses/${ids.review}/findings/${first.id}/comments`,
      { text: "@scr-app please check the path to the press release valve." },
    );
    expect(c.status, JSON.stringify(c.body)).toBe(200);
  }
  ids.draft = await analyse(eng, "Muting timer change (draft)");

  const app = await login("scr-app", OWN_PW);
  const ok = await call(app, "POST", `/projects/${ids.pid}/analyses/${ids.approved}/decisions`, {
    action: "approve",
    reason: "Reviewed the path to SF-03 and the suggested re-test VT-03.",
    password: OWN_PW,
    statement_confirmed: true,
  });
  expect(ok.status, JSON.stringify(ok.body)).toBe(200);

  const rev = await login("scr-rev");
  const view = await (await rev.ctx.get(`/api/v1/projects/${ids.pid}/releases`)).json();
  const cand = (
    view.candidates as { analysis_id: string; suggested_tests: { id: string }[] }[]
  ).find((c) => c.analysis_id === ids.approved);
  const tests = await call(rev, "PUT", `/projects/${ids.pid}/analyses/${ids.approved}/tests`, {
    acceptance_confirmed: true,
    tests: (cand?.suggested_tests ?? []).map((s, i) => ({
      test_id: s.id,
      outcome: "passed",
      reference: `Test report TR-2026-118, page ${i + 4}`,
      note: "",
    })),
  });
  expect(tests.status, JSON.stringify(tests.body)).toBe(200);

  const mgr = await login("scr-mgr");
  const rel = await call(mgr, "POST", `/projects/${ids.pid}/releases`, {
    label: "2.3",
    manufacturer: "Example Machines GmbH (SYNTHETIC)",
    machine_type: "Press P-100",
    language: "en",
    export_method: "user-export",
    signatures: [
      {
        name: "F-collective signature",
        value: "0x1A2B3C4D",
        source: "safety printout (SYNTHETIC)",
      },
    ],
    identification: [
      { name: "SafetyMain", kind: "block", version: "1.0", file: "safety/SafetyMain.s7dcl" },
    ],
    analyses: [ids.approved],
  });
  expect(rel.status, JSON.stringify(rel.body)).toBe(201);
  ids.release = (rel.body as { id: string }).id;
  const ser = await call(mgr, "POST", `/projects/${ids.pid}/releases/${ids.release}/serials`, {
    serials: "P-0098..P-0100",
    date: "2026-12-17",
  });
  expect(ser.status, JSON.stringify(ser.body)).toBe(200);
});

const LANGS = [
  { code: "en", button: "EN", light: "Light", dark: "Dark" },
  { code: "de", button: "DE", light: "Hell", dark: "Dunkel" },
] as const;
const WIDTHS = [1440, 390] as const;

async function settle(page: Page): Promise<void> {
  await page.waitForFunction(() => document.querySelector('[aria-busy="true"]') === null, null, {
    timeout: 20_000,
  });
  await page.waitForTimeout(400);
}

/** Opens a page by its hash without reloading, so language and theme stay as switched. */
async function open(page: Page, hash: string): Promise<void> {
  await page.evaluate((h) => {
    window.location.hash = h;
  }, hash);
  await page.waitForFunction(
    (h) => window.location.hash === h && document.querySelector("main h2") !== null,
    hash,
  );
  await page.waitForTimeout(250);
  await settle(page);
}

async function tour(page: Page, who: string, pages: [string, string][]): Promise<void> {
  const out = OUT ?? "";
  mkdirSync(out, { recursive: true });
  for (const lang of LANGS) {
    await page.setViewportSize({ width: 1440, height: 1000 });
    await page.getByRole("button", { name: lang.button, exact: true }).first().click();
    for (const theme of ["light", "dark"] as const) {
      await page.setViewportSize({ width: 1440, height: 1000 });
      await page.getByRole("button", { name: lang[theme], exact: true }).first().click();
      await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
      for (const [name, hash] of pages) {
        await page.setViewportSize({ width: 1440, height: 1000 });
        await open(page, hash);
        for (const w of WIDTHS) {
          await page.setViewportSize({ width: w, height: w === 1440 ? 1000 : 844 });
          await settle(page);
          await page.screenshot({
            path: join(out, `${name}-${w}-${theme}-${lang.code}.png`),
            fullPage: true,
          });
        }
      }
    }
  }
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.getByRole("button", { name: "EN", exact: true }).first().click();
  void who;
}

async function signIn(page: Page, username: string, password = PASSWORD): Promise<void> {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await page.getByLabel("Username").fill(username);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Dashboard" })).toBeVisible();
}

test("login page", async ({ page }) => {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();
  const out = OUT ?? "";
  mkdirSync(out, { recursive: true });
  for (const lang of LANGS) {
    await page.setViewportSize({ width: 1440, height: 1000 });
    await page.getByRole("button", { name: lang.button, exact: true }).first().click();
    for (const theme of ["light", "dark"] as const) {
      await page.setViewportSize({ width: 1440, height: 1000 });
      await page.getByRole("button", { name: lang[theme], exact: true }).first().click();
      for (const w of WIDTHS) {
        await page.setViewportSize({ width: w, height: w === 1440 ? 1000 : 844 });
        await settle(page);
        await page.screenshot({
          path: join(out, `login-${w}-${theme}-${lang.code}.png`),
          fullPage: true,
        });
      }
    }
  }
});

test("approver pages", async ({ page }) => {
  await signIn(page, "scr-app", OWN_PW);
  const a = `#/projects/${ids.pid}/analyses`;
  await tour(page, "app", [
    ["dashboard", "#/dashboard"],
    ["projects", "#/projects"],
    ["project", `#/projects/${ids.pid}`],
    ["analysis-review", `${a}/${ids.review}`],
    ["analysis-approved", `${a}/${ids.approved}`],
    ["changes", `${a}/${ids.review}/changes`],
    ["trace", `${a}/${ids.review}/trace/SF-03`],
    ["account", "#/account"],
    ["not-found", "#/nowhere"],
    ["settings", "#/settings"],
    ["help", "#/help"],
  ]);
});

test("author pages", async ({ page }) => {
  await signIn(page, "scr-eng");
  await tour(page, "eng", [
    ["dashboard-author", "#/dashboard"],
    ["project-author", `#/projects/${ids.pid}`],
    ["analysis-draft", `#/projects/${ids.pid}/analyses/${ids.draft}`],
  ]);
});

test("release manager pages", async ({ page }) => {
  await signIn(page, "scr-mgr");
  await tour(page, "mgr", [
    ["releases", `#/projects/${ids.pid}/releases`],
    ["serial", `#/projects/${ids.pid}/serials/P-0099`],
  ]);
});

test("administrator pages", async ({ page }) => {
  await signIn(page, "admin");
  await tour(page, "admin", [
    ["users", "#/admin/users"],
    ["project-admin", `#/projects/${ids.pid}`],
  ]);
});
