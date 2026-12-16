// Core M7 journey (master prompt M7 acceptance): an engineer creates a change analysis, the
// author's own approval is refused (four-eyes), a different reviewer approves with reason and
// re-authentication, and the signed record downloads and passes `logicproof verify`. Every
// screen is checked with axe-core against WCAG 2.0/2.1/2.2 A and AA rules, in EN and DE.
import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";
import { PASSWORD } from "./global-setup";

test.describe.configure({ mode: "serial" });

const env = (name: string): string => {
  const v = process.env[name];
  if (v === undefined) throw new Error(`${name} not set (global setup did not run)`);
  return v;
};

const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const shots = process.env.LP_E2E_SHOTS;

/** Runs axe on the current page; fails with a readable list of violations. */
async function expectAccessible(page: Page, label: string): Promise<void> {
  const result = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  const found = result.violations.map(
    (v) =>
      `${label}: ${v.id} (${v.impact}) ${v.help}\n  ${v.nodes.map((n) => n.target.join(" ")).join("\n  ")}`,
  );
  expect(found, found.join("\n")).toEqual([]);
}

async function shot(page: Page, name: string): Promise<void> {
  if (shots === undefined) return;
  mkdirSync(shots, { recursive: true });
  await page.screenshot({ path: join(shots, `${name}.png`), fullPage: true });
}

async function setLanguage(page: Page, code: "EN" | "DE"): Promise<void> {
  await page.getByRole("button", { name: code, exact: true }).click();
}

async function signIn(page: Page, username: string): Promise<void> {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/projects`);
  await page.getByLabel("Username").fill(username);
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Projects" })).toBeVisible();
}

let analysisUrl = "";
let recordPath = "";
let keyPath = "";

test("login page is accessible in English and German", async ({ page }) => {
  await page.goto(env("LP_E2E_BASE_URL"));
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();
  await expectAccessible(page, "login EN");
  await shot(page, "01-login");
  await setLanguage(page, "DE");
  await expect(page.getByRole("heading", { level: 2, name: "Anmelden" })).toBeVisible();
  await expectAccessible(page, "login DE");
  // Wrong password: a localised error, no session.
  await page.getByLabel("Benutzername").fill("eng");
  await page.getByLabel("Passwort").fill("not the password");
  await page.getByRole("button", { name: "Anmelden" }).click();
  await expect(page.getByText("Benutzername oder Passwort ist falsch.")).toBeVisible();
});

test("engineer creates a change analysis; own approval is refused", async ({ page }) => {
  await signIn(page, "eng");
  await expectAccessible(page, "projects");
  await page.getByRole("link", { name: "Press line 7" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Press line 7" })).toBeVisible();
  await expectAccessible(page, "project");

  // A path outside the input root is refused with an explanation.
  await page.getByLabel(/^Title/).fill("Release interlock AND to OR");
  await page.getByLabel(/^Old version folder/).fill("../press/old");
  await page.getByLabel(/^New version folder/).fill("press/new");
  await page.getByLabel(/^Safety-function register/).fill("press/register.json");
  await page.getByLabel(/^Model hints/).fill("press/hints.json");
  await page.getByRole("button", { name: "Run analysis" }).click();
  await expect(page.getByText(/The path is not valid/)).toBeVisible();

  await page.getByLabel(/^Old version folder/).fill("press/old");
  await shot(page, "02-project-new-analysis");
  await page.getByRole("button", { name: "Run analysis" }).click();
  await expect(
    page.getByRole("heading", { level: 2, name: /Release interlock AND to OR/ }),
  ).toBeVisible();
  analysisUrl = page.url();

  // Verdicts with evidence: SF-03 affected via rule V2, SF-01 not affected; VT-03 suggested.
  const sf03 = page.getByRole("article", { name: /^SF-03/ });
  await expect(sf03.getByText("Affected", { exact: true })).toBeVisible();
  await expect(sf03.getByText("Rule V2")).toBeVisible();
  await expect(sf03.getByRole("navigation", { name: "Evidence path for SF-03" })).toBeVisible();
  const sf01 = page.getByRole("article", { name: /^SF-01/ });
  await expect(sf01.getByText("Not affected", { exact: true })).toBeVisible();
  await expect(page.getByRole("rowheader", { name: /VT-03/ })).toBeVisible();
  await expectAccessible(page, "analysis draft");

  await page.getByRole("button", { name: "Send to review" }).click();
  await expect(page.getByText("Sent to review.")).toBeVisible();
  await expect(page.getByText("In review", { exact: true }).first()).toBeVisible();

  // Four-eyes: the author holds the approver role but cannot approve their own analysis.
  await expect(page.getByText("You cannot approve this analysis")).toBeVisible();
  await expect(page.getByText(/Four-eyes rule: you authored this analysis/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Approve impact analysis" })).toHaveCount(0);
  await expectAccessible(page, "analysis in review (author)");
  await shot(page, "03-analysis-author-in-review");

  // The server refuses it too, whatever the UI shows.
  const session = await (await page.request.get(`${env("LP_E2E_BASE_URL")}/api/v1/session`)).json();
  const [, , pid, , aid] = new URL(analysisUrl).hash.split("/"); // #/projects/P/analyses/A
  const res = await page.request.post(
    `${env("LP_E2E_BASE_URL")}/api/v1/projects/${pid}/analyses/${aid}/decisions`,
    {
      headers: { "X-CSRF-Token": session.csrf_token },
      data: {
        action: "approve",
        reason: "Approving my own change analysis.",
        password: PASSWORD,
        statement_confirmed: true,
      },
    },
  );
  expect(res.status()).toBe(403);
  expect((await res.json()).violations).toContain("four-eyes.author");
});

test("a different reviewer approves; the signed record downloads", async ({ page }) => {
  expect(analysisUrl).not.toBe("");
  await signIn(page, "rev");
  await page.goto(analysisUrl);
  await expect(page.getByRole("button", { name: "Approve impact analysis" })).toBeVisible();
  await expectAccessible(page, "analysis in review (reviewer)");

  // Client-side checks first: nothing is sent without reason, statement and password.
  await page.getByRole("button", { name: "Approve impact analysis" }).click();
  await expect(page.getByRole("alert")).toContainText("Confirm the approval statement.");

  await page
    .getByRole("textbox", { name: /^Reason/ })
    .first()
    .fill("Evidence path for SF-03 checked; re-test VT-03 is planned for the next shift.");
  await page.getByRole("checkbox").check();
  await page.getByLabel(/^Your password/).fill(PASSWORD);
  await page.getByRole("button", { name: "Approve impact analysis" }).click();
  await expect(page.getByRole("heading", { name: "Signed change record" })).toBeVisible();
  await expect(page.getByText("Approved", { exact: true }).first()).toBeVisible();
  await expect(page.getByText("Rita Reviewer (Safety approver)", { exact: true })).toBeVisible();
  await expectAccessible(page, "analysis approved EN");
  await shot(page, "04-analysis-approved");

  const dir = join(env("LP_E2E_TMP"), "downloads");
  mkdirSync(dir, { recursive: true });
  const [record] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("link", { name: "Download change record" }).click(),
  ]);
  recordPath = join(dir, "record.json");
  await record.saveAs(recordPath);
  const [key] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("link", { name: "Download public key" }).click(),
  ]);
  keyPath = join(dir, "server.pub");
  await key.saveAs(keyPath);
  expect(readFileSync(keyPath, "utf8")).toBe(
    readFileSync(join(env("LP_E2E_TMP"), "keys/server.pub"), "utf8"),
  );

  await setLanguage(page, "DE");
  await expect(page.getByRole("heading", { name: "Signierter Änderungsnachweis" })).toBeVisible();
  await expect(page.getByText("Betroffen", { exact: true }).first()).toBeVisible();
  await expectAccessible(page, "analysis approved DE");
  await shot(page, "05-analysis-approved-de");
});

test("the downloaded record passes logicproof verify offline", () => {
  expect(recordPath).not.toBe("");
  const press = join(env("LP_E2E_TMP"), "inputs/press");
  const r = spawnSync(
    env("LP_E2E_LOGICPROOF"),
    [
      "verify",
      "--pubkey",
      keyPath,
      "--old",
      join(press, "old"),
      "--new",
      join(press, "new"),
      "--register",
      join(press, "register.json"),
      "--hints",
      join(press, "hints.json"),
      recordPath,
    ],
    { encoding: "utf8" },
  );
  expect(r.status, `${r.stdout}\n${r.stderr}`).toBe(0);
  expect(r.stdout).not.toContain("FAILED");
});
