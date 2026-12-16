// Release evidence pack journey (ADR-0040; PRD J5, J6, FR-061..FR-069) against the real
// lp-server. Self-contained: it creates its own accounts, project and an approved analysis
// through the API, then in the browser:
//
// 1. The safety reviewer records the test results on the Releases page.
// 2. The release manager creates a release (a first attempt without a label is refused with
//    the list of missing items), downloads the evidence pack and `logicproof verify-pack`
//    checks it offline (exit 0); one changed byte fails and names the element.
// 3. The release manager assigns serial numbers and opens the serial timeline (J6).
// 4. axe WCAG 2.2 A/AA on the Releases and Serial pages (EN and DE) and reflow at 320 CSS px.
import { spawnSync } from "node:child_process";
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import {
  type APIRequestContext,
  expect,
  type Page,
  request as playwrightRequest,
  test,
} from "@playwright/test";
import { PASSWORD } from "./global-setup";

/** A confirmation dialog (ADR-0049) is open with focus on Cancel; choose its confirm button. */
async function confirmDialog(page: Page, name: string): Promise<void> {
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Cancel", exact: true })).toBeFocused();
  await dialog.getByRole("button", { name, exact: true }).click();
  await expect(dialog).toHaveCount(0);
}

/** Optional screenshots and command output for people (`LP_E2E_SHOTS=<dir> just e2e`). */
const shots = process.env.LP_E2E_SHOTS;
async function shot(page: Page, name: string): Promise<void> {
  if (shots === undefined) return;
  mkdirSync(shots, { recursive: true });
  await page.screenshot({ path: join(shots, `${name}.png`), fullPage: true });
}
function keep(name: string, text: string): void {
  if (shots === undefined) return;
  mkdirSync(shots, { recursive: true });
  writeFileSync(join(shots, name), text);
}

test.describe.configure({ mode: "serial" });

const env = (name: string): string => {
  const v = process.env[name];
  if (v === undefined) throw new Error(`${name} not set (global setup did not run)`);
  return v;
};

const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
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

const ids = { pid: "", aid: "" };

test.beforeAll(async () => {
  const admin = await login("admin");
  const people = [
    ["rel-eng", "Ella Engineer", ["author"]],
    ["rel-app", "Arne Approver", ["safety-approver"]],
    ["rel-rev", "Rita Reviewer", ["safety-reviewer"]],
    ["rel-mgr", "Max Release", ["release-manager"]],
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
  const p = await call(admin, "POST", "/projects", { name: "Release line" });
  expect(p.status).toBe(201);
  ids.pid = (p.body as { id: string }).id;
  for (const [u, , roles] of people) {
    const r = await call(admin, "PUT", `/projects/${ids.pid}/members/${u}`, { roles });
    expect(r.status).toBe(204);
  }
  // F-05: the approver sets her own password so one administrator does not control both.
  const app0 = await login("rel-app");
  const pw = await call(app0, "PUT", "/session/password", {
    current_password: PASSWORD,
    new_password: OWN_PW,
  });
  expect(pw.status, JSON.stringify(pw.body)).toBe(204);

  const eng = await login("rel-eng");
  const started = await call(eng, "POST", `/projects/${ids.pid}/analyses`, {
    title: "Release interlock AND to OR",
    old_path: "press/old",
    new_path: "press/new",
    register_path: "press/register.json",
    hints_path: "press/hints.json",
  });
  expect(started.status, JSON.stringify(started.body)).toBe(202);
  let job = started.body as { id: string; state: string; analysis_id: string | null };
  for (let i = 0; i < 600 && (job.state === "queued" || job.state === "running"); i += 1) {
    await new Promise((r) => setTimeout(r, 100));
    job = await (await eng.ctx.get(`/api/v1/projects/${ids.pid}/jobs/${job.id}`)).json();
  }
  expect(job.state, JSON.stringify(job)).toBe("done");
  ids.aid = job.analysis_id ?? "";
  const base = `/projects/${ids.pid}/analyses/${ids.aid}`;
  const detail = await (await eng.ctx.get(`/api/v1${base}`)).json();
  for (const f of detail.findings as {
    id: string;
    allowed: string[];
    justification_required: string[];
  }[]) {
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
  const app = await login("rel-app", OWN_PW);
  const ok = await call(app, "POST", `${base}/decisions`, {
    action: "approve",
    reason: "Reviewed the path to SF-03 and the suggested re-test VT-03.",
    password: OWN_PW,
    statement_confirmed: true,
  });
  expect(ok.status, JSON.stringify(ok.body)).toBe(200);
});

async function signIn(page: Page, username: string): Promise<void> {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await page.getByLabel("Username").fill(username);
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Dashboard" })).toBeVisible();
}

async function openReleases(page: Page): Promise<void> {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/projects/${ids.pid}`);
  await page.getByRole("link", { name: "Releases and serial numbers" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Releases" })).toBeVisible();
}

async function axe(page: Page, name: string): Promise<void> {
  const r = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  expect(
    r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`),
    `${name}: axe WCAG 2.2 A/AA`,
  ).toEqual([]);
}

async function noHorizontalScroll(page: Page, name: string): Promise<void> {
  await page.setViewportSize({ width: 320, height: 800 });
  await page.evaluate(
    () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))),
  );
  const over = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(over, `${name}: no horizontal scrolling at 320 CSS px`).toBeLessThanOrEqual(1);
  await page.setViewportSize({ width: 1440, height: 1000 });
}

test("the reviewer records the test results", async ({ page }) => {
  await signIn(page, "rel-rev");
  await openReleases(page);
  const waiting = page.getByRole("table", { name: "Approved changes and their recorded tests" });
  await expect(waiting.getByText("Not recorded")).toBeVisible();
  await expect(page.getByRole("button", { name: "Create release" })).toHaveCount(0);
  await axe(page, "releases (reviewer)");
  const refs = page.getByRole("textbox", { name: /^Where the result is documented/ });
  const n = await refs.count();
  expect(n).toBeGreaterThan(0);
  for (let i = 0; i < n; i += 1) await refs.nth(i).fill(`Test report TR-2026-118, page ${i + 4}`);
  await page.getByRole("checkbox", { name: /acceptance steps/ }).check();
  await page.getByRole("button", { name: "Save test results" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Test results saved" })).toBeVisible();
  await expect(waiting.getByText(/Recorded .* by Rita Reviewer/)).toBeVisible();
});

test("the release manager creates a release and the pack verifies offline", async ({ page }) => {
  await signIn(page, "rel-mgr");
  await openReleases(page);
  // Refused with the list of what is missing (FR-062).
  await page.getByRole("button", { name: "Create release" }).click();
  const alert = page.getByRole("alert");
  await expect(alert).toContainText("The release was not created");
  await expect(alert.getByRole("listitem").first()).toBeVisible();
  await axe(page, "releases (refused)");

  await page.getByLabel("Release label (required)").fill("2.3");
  await page.getByLabel("Manufacturer (required)").fill("Example Machines GmbH (SYNTHETIC)");
  await page.getByLabel("Machine type (required)").fill("Press P-100");
  await page.getByLabel("Signature name").fill("F-collective signature");
  await page.getByLabel("Value").fill("0x1A2B3C4D");
  await page.getByLabel("Where it was read").fill("safety printout, page 1 (SYNTHETIC)");
  const ident = page.getByRole("group", { name: "Identification manifest" });
  await ident.getByLabel("Name").fill("SafetyMain");
  await ident.getByLabel("Kind").selectOption("block");
  await ident.getByLabel("Version").fill("1.0");
  await ident.getByLabel(/Export file/).fill("safety/SafetyMain.s7dcl");
  await page.getByRole("button", { name: "Create release" }).click();
  // ADR-0049: a release is permanent; the dialog says so before it is made.
  await expect(page.getByRole("dialog")).toContainText("cannot be deleted");
  await confirmDialog(page, "Create the release");
  await expect(
    page.getByRole("status").filter({ hasText: "Release 2.3 was created" }),
  ).toBeVisible();
  await shot(page, "rel-01-release-created");

  const releases = page.getByRole("table", { name: "Releases of this project" });
  const link = releases.getByRole("link", { name: /^Download pack lp-pack-/ });
  const download = page.waitForEvent("download");
  await link.click();
  const file = await (await download).path();
  const tmp = env("LP_E2E_TMP");
  const pack = join(tmp, "release-pack.tar");
  writeFileSync(pack, readFileSync(file));
  const pub = join(tmp, "keys/server.pub");
  const ok = spawnSync(env("LP_E2E_LOGICPROOF"), ["verify-pack", "--pubkey", pub, pack], {
    encoding: "utf8",
  });
  expect(ok.status, `${ok.stdout}\n${ok.stderr}`).toBe(0);
  expect(ok.stdout).toMatch(/all \d+ checks passed/);
  keep("rel-verify-pack-ok.txt", ok.stdout);
  // One changed byte in an element file fails and names the element (FR-063).
  const dir = join(tmp, "release-pack");
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir);
  const x = spawnSync("tar", ["-xf", pack, "-C", dir], { encoding: "utf8" });
  expect(x.status, x.stderr).toBe(0);
  const [top] = readdirSync(dir);
  const root = join(dir, top ?? "");
  const ok2 = spawnSync(env("LP_E2E_LOGICPROOF"), ["verify-pack", "--pubkey", pub, root], {
    encoding: "utf8",
  });
  expect(ok2.status, `${ok2.stdout}\n${ok2.stderr}`).toBe(0);
  const target = join(root, "elements/EP-07-revalidation.json");
  const bytes = readFileSync(target);
  bytes[0] = bytes[0] === 0x7b ? 0x20 : 0x7b;
  writeFileSync(target, bytes);
  const no = spawnSync(env("LP_E2E_LOGICPROOF"), ["verify-pack", "--pubkey", pub, root], {
    encoding: "utf8",
  });
  expect(no.status).not.toBe(0);
  keep("rel-verify-pack-tampered.txt", `${no.stdout}${no.stderr}`);
  expect(`${no.stdout}${no.stderr}`).toMatch(
    /FAILED \(1 of \d+ checks\): EP-07 elements\/EP-07-revalidation\.json/,
  );
  await noHorizontalScroll(page, "releases");
});

test("serial numbers and the serial timeline", async ({ page }) => {
  await signIn(page, "rel-mgr");
  await openReleases(page);
  await page.getByLabel("Serial numbers (required)").fill("P-0098..P-0100");
  await page.getByLabel(/Upload or commissioning date/).fill("2026-12-17");
  await page.getByRole("button", { name: "Assign" }).click();
  await expect(
    page.getByRole("status").filter({ hasText: "3 serial numbers assigned" }),
  ).toBeVisible();
  const table = page.getByRole("table", { name: "Serial numbers and the release in force" });
  await table.getByRole("link", { name: "P-0099" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Serial number P-0099" })).toBeVisible();
  const timeline = page.getByRole("table", { name: "Release history of this serial number" });
  await expect(timeline.getByText("In force")).toBeVisible();
  await shot(page, "rel-02-serial-timeline");
  await axe(page, "serial timeline");
  await noHorizontalScroll(page, "serial timeline");
  await page.getByRole("button", { name: "DE", exact: true }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Seriennummer P-0099" })).toBeVisible();
  await axe(page, "serial timeline DE");
  await page.getByRole("link", { name: "Zurück zu den Releases" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Releases" })).toBeVisible();
  await axe(page, "releases DE");
  await page.getByRole("button", { name: "EN", exact: true }).click();
});
