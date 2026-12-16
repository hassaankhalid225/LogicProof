// M7 journey (master prompt M7 acceptance): an administrator adds the accounts, the project
// and the roles through the UI; an engineer creates change analyses (one with a typed
// vendor-compare list); the author's own approval is refused (four-eyes); a different
// reviewer sees the reviews waiting on the dashboard and approves one with the mouse and one
// with the keyboard only; the signed record and the signed approval statement download and
// pass `logicproof verify --approval`. ADR-0034: the engineer records a disposition for every
// finding before submission (by keyboard for one), mentions the reviewer in a comment, the
// reviewer sees the in-app notification, the approval binds the dispositions (approval/3), and a
// disposition changed after the approval withdraws it (FR-054). ADR-0038: the safety rule checks
// run with every analysis; the rule finding gets an accepted deviation with a sentence, and every
// rule's check status is visible in EN and DE. Every screen is checked with axe-core against WCAG
// 2.0/2.1/2.2 A and AA rules in the light and the dark theme (EN, and DE where shown), and
// for reflow at 320 CSS px (400 % zoom of a 1280 px window).
import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { expect, type Locator, type Page, test } from "@playwright/test";
import { PASSWORD } from "./global-setup";

/** A confirmation dialog (ADR-0049) is open with focus on Cancel; choose its confirm button. */
async function confirmDialog(page: Page, name: string): Promise<void> {
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Cancel", exact: true })).toBeFocused();
  await dialog.getByRole("button", { name, exact: true }).click();
  await expect(dialog).toHaveCount(0);
}

/** The same with the keyboard only: Tab from Cancel to the confirm button, then Enter. */
async function confirmDialogByKeyboard(page: Page, name: string): Promise<void> {
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Cancel", exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(dialog.getByRole("button", { name, exact: true })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(dialog).toHaveCount(0);
}

test.describe.configure({ mode: "serial" });

const env = (name: string): string => {
  const v = process.env[name];
  if (v === undefined) throw new Error(`${name} not set (global setup did not run)`);
  return v;
};

const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const shots = process.env.LP_E2E_SHOTS;
const THEME_BUTTONS: Record<string, { light: string; dark: string }> = {
  en: { light: "Light", dark: "Dark" },
  de: { light: "Hell", dark: "Dunkel" },
};

async function axe(page: Page, label: string): Promise<string[]> {
  const result = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  return result.violations.map(
    (v) =>
      `${label}: ${v.id} (${v.impact}) ${v.help}\n  ${v.nodes.map((n) => n.target.join(" ")).join("\n  ")}`,
  );
}

async function setTheme(page: Page, theme: "light" | "dark"): Promise<void> {
  const lang = await page.evaluate(() => document.documentElement.lang);
  const names = THEME_BUTTONS[lang] ?? THEME_BUTTONS.en;
  if (names === undefined) throw new Error("no theme button names");
  await page.getByRole("button", { name: names[theme], exact: true }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
}

/**
 * Runs axe on the current page in the light and in the dark theme (switched with the theme
 * buttons, then back to light); fails with a readable list of violations.
 */
async function expectAccessible(page: Page, label: string): Promise<void> {
  const found = await axe(page, `${label} [light]`);
  await setTheme(page, "dark");
  found.push(...(await axe(page, `${label} [dark]`)));
  await setTheme(page, "light");
  expect(found, found.join("\n")).toEqual([]);
}

/**
 * WCAG 1.4.10 reflow: at 320 CSS px wide the page needs no horizontal scrolling. Data tables
 * may scroll inside their own wrapper (a 1.4.10 exception for two-dimensional content), so
 * only the document and the main region are measured; offending elements are listed.
 */
async function expectReflow(page: Page, label: string): Promise<void> {
  const size = page.viewportSize();
  await page.setViewportSize({ width: 320, height: 720 });
  const r = await page.evaluate(() => {
    const doc = document.documentElement;
    const main = document.getElementById("main");
    const offenders: string[] = [];
    for (const el of Array.from(document.querySelectorAll("body *"))) {
      if (el.closest(".lp-table-wrap") !== null) continue;
      const box = el.getBoundingClientRect();
      if (box.width > 0 && box.right > doc.clientWidth + 1) {
        offenders.push(`${el.tagName.toLowerCase()}.${el.className} right=${box.right}`);
      }
    }
    return {
      doc: doc.scrollWidth - doc.clientWidth,
      main: main === null ? 0 : main.scrollWidth - main.clientWidth,
      offenders: offenders.slice(0, 10),
    };
  });
  if (size !== null) await page.setViewportSize(size);
  expect(
    { doc: r.doc <= 0, main: r.main <= 0 },
    `${label}: horizontal overflow at 320 px (document ${r.doc}px, main ${r.main}px)\n  ${r.offenders.join("\n  ")}`,
  ).toEqual({ doc: true, main: true });
}

/** Presses Tab until `target` has focus (keyboard only); checks a visible focus indicator. */
async function tabTo(page: Page, target: Locator, what: string, max = 250): Promise<void> {
  for (let i = 0; i < max; i += 1) {
    await page.keyboard.press("Tab");
    if (await target.evaluate((el) => el === document.activeElement).catch(() => false)) {
      const ring = await target.evaluate((el) => {
        const cs = getComputedStyle(el);
        return (cs.outlineStyle !== "none" && cs.outlineWidth !== "0px") || cs.boxShadow !== "none";
      });
      expect(ring, `${what}: no visible focus indicator`).toBe(true);
      return;
    }
  }
  throw new Error(`${what} not reached with Tab in ${max} steps`);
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
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await page.getByLabel("Username").fill(username);
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Dashboard" })).toBeVisible();
}

function nav(page: Page, name: string): Locator {
  return page.getByRole("navigation", { name: "Main" }).getByRole("link", { name, exact: true });
}

/** The card of the finding about `subject` (block name or function id). */
function findingCard(page: Page, subject: string): Locator {
  return page.getByRole("article", { name: new RegExp(`: ${subject}$`) });
}

const SENTENCE = "Checked with the engineer: this block is generated by the system.";

/**
 * Records a disposition for every finding that has none: "Change confirmed" where the finding
 * accepts it, otherwise "Not relevant" with a one-sentence justification.
 */
async function disposeAll(page: Page): Promise<void> {
  for (let i = 0; i < 50; i += 1) {
    const open = page.locator("article.lp-finding--open");
    if ((await open.count()) === 0) return;
    const id = await open.first().getAttribute("id");
    const card = page.locator(`[id="${id}"]`);
    const confirm = card.getByRole("radio", { name: /^Change confirmed/ });
    if ((await confirm.count()) > 0) {
      await confirm.check();
    } else {
      await card.getByRole("radio", { name: /^Not relevant/ }).check();
    }
    // Reconciliation findings need a reason for every kind (FR-040).
    const required = card.getByRole("textbox", { name: "Justification (required)" });
    if ((await required.count()) > 0) await required.fill(SENTENCE);
    await card.getByRole("button", { name: "Record disposition" }).click();
    await expect(card.getByText(/Disposition recorded for/)).toBeVisible();
    await expect(card).not.toHaveClass(/lp-finding--open/);
  }
  throw new Error("findings left without a disposition");
}

const FIRST = "Release interlock AND to OR";
const SECOND = "Second review: keyboard approval";
let analysisUrl = "";
let recordPath = "";
let approvalPath = "";
let keyPath = "";
let record2Path = "";
let approval2Path = "";

test("login page is accessible in English and German", async ({ page }) => {
  await page.goto(env("LP_E2E_BASE_URL"));
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();
  await expectAccessible(page, "login EN");
  await expectReflow(page, "login");
  await shot(page, "01-login");
  await setLanguage(page, "DE");
  await expect(page.getByRole("heading", { level: 2, name: "Anmelden" })).toBeVisible();
  await expectAccessible(page, "login DE");
  // Wrong password: a localised error, no session.
  await page.getByLabel("Benutzername").fill("admin");
  await page.getByLabel("Passwort").fill("not the password");
  await page.getByRole("button", { name: "Anmelden" }).click();
  await expect(page.getByText("Benutzername oder Passwort ist falsch.")).toBeVisible();
});

test("administrator adds accounts, the project and the roles through the UI", async ({ page }) => {
  await signIn(page, "admin");
  await expect(page.getByText(/There are no projects yet/)).toBeVisible();
  await expectAccessible(page, "dashboard (admin, empty)");

  await nav(page, "Users").click();
  await expect(page.getByRole("heading", { level: 2, name: "Users" })).toBeVisible();
  await expect(nav(page, "Users")).toHaveAttribute("aria-current", "page");
  await expectAccessible(page, "users");

  // A weak password is refused by the server; both password fields are cleared.
  await page.getByLabel(/^Username/).fill("weak");
  await page.getByLabel(/^Display name/).fill("Weak Password");
  await page.getByLabel(/^Initial password/).fill("short");
  await page.getByLabel(/^Repeat the password/).fill("short");
  await page.getByRole("button", { name: "Add user" }).click();
  await expect(page.getByRole("alert")).toContainText("The password does not meet the rules");
  await expect(page.getByLabel(/^Initial password/)).toHaveValue("");

  for (const [username, name] of [
    ["eng", "Erik Engineer"],
    ["rev", "Rita Reviewer"],
  ] as const) {
    await page.getByLabel(/^Username/).fill(username);
    await page.getByLabel(/^Display name/).fill(name);
    await page.getByLabel(/^Initial password/).fill(PASSWORD);
    await page.getByLabel(/^Repeat the password/).fill(PASSWORD);
    await page.getByRole("button", { name: "Add user" }).click();
    await expect(
      page.getByText(`Account ${username} added. The password is not shown again.`),
    ).toBeVisible();
    await expect(page.getByRole("cell", { name, exact: true })).toBeVisible();
    await expect(page.getByLabel(/^Initial password/)).toHaveValue("");
    await expect(page.getByLabel(/^Repeat the password/)).toHaveValue("");
  }
  // The password is never shown again: not in the page, not in the account list.
  expect(await page.content()).not.toContain(PASSWORD);
  const users = await (await page.request.get(`${env("LP_E2E_BASE_URL")}/api/v1/users`)).text();
  expect(users).not.toContain(PASSWORD);
  expect(users).not.toContain("argon2");
  await expectAccessible(page, "users (after adding)");
  await shot(page, "m7b-02-admin-users");

  await nav(page, "Projects").click();
  await page.getByLabel("Project name").fill("Press line 7");
  await page.getByRole("button", { name: "Create project" }).click();
  await page.getByRole("link", { name: "Press line 7" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Press line 7" })).toBeVisible();
  await expect(page.getByText("This project has no members yet.")).toBeVisible();

  // The engineer may also approve in general, so the refusal later is the four-eyes rule.
  const roles = page.getByRole("group", { name: "Roles" });
  for (const [username, name, assigned] of [
    ["eng", "Erik Engineer", ["Author", "Safety approver"]],
    ["rev", "Rita Reviewer", ["Safety approver"]],
  ] as const) {
    await page.getByLabel("Person").selectOption(username);
    for (const role of assigned) await roles.getByLabel(role, { exact: true }).check();
    await page.getByRole("button", { name: "Save roles" }).click();
    await expect(page.getByText(`Roles of ${name} saved.`)).toBeVisible();
    await expect(
      page.getByRole("row", { name: `${name} ${username} ${assigned.join(", ")}` }),
    ).toBeVisible();
  }
  await expectAccessible(page, "project (admin, members)");
  await shot(page, "m7b-03-project-members");

  // The dashboard shows administrators counts only.
  await nav(page, "Dashboard").click();
  await expect(page.getByText(/you see the number of analyses only/)).toBeVisible();
  await expectAccessible(page, "dashboard (admin)");
});

test("engineer creates change analyses; own approval is refused", async ({ page }) => {
  await signIn(page, "eng");
  await expectAccessible(page, "dashboard (engineer, empty)");
  await page.getByRole("link", { name: "Press line 7" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Press line 7" })).toBeVisible();
  await expectAccessible(page, "project");

  // A path outside the input root is refused with an explanation.
  await page.getByLabel(/^Title/).fill(FIRST);
  await page.getByLabel(/^Old version folder/).fill("../press/old");
  await page.getByLabel(/^New version folder/).fill("press/new");
  await page.getByLabel(/^Safety-function register/).fill("press/register.json");
  await page.getByLabel(/^Model hints/).fill("press/hints.json");
  // The vendor-compare list the engineer typed; the server binds the signed-in author as the
  // person who typed it (ADR-0027 condition 3), so there is no field for a name.
  await page.getByLabel(/^Vendor compare list \(JSON\)/).fill("press/vc.json");
  await expect(page.getByLabel(/^Typed by/)).toHaveCount(0);
  await page.getByRole("button", { name: "Run analysis" }).click();
  await expect(page.getByText(/The path is not valid/)).toBeVisible();

  await page.getByLabel(/^Old version folder/).fill("press/old");
  await shot(page, "02-project-new-analysis");
  // The analysis runs as a job in a separate lp-analyzer process; the page polls it and opens
  // the result when it is done.
  await page.getByRole("button", { name: "Run analysis" }).click();
  await expect(page.getByRole("heading", { level: 2, name: new RegExp(FIRST) })).toBeVisible({
    timeout: 60_000,
  });
  analysisUrl = page.url();
  await expect(page.getByText("typed by Erik Engineer")).toBeVisible();

  // Verdicts with evidence: SF-03 affected via rule V2, SF-01 not affected; VT-03 suggested.
  const sf03 = page.getByRole("article", { name: /^SF-03/ });
  await expect(sf03.getByText("Affected", { exact: true })).toBeVisible();
  await expect(sf03.getByText("Rule V2")).toBeVisible();
  await expect(sf03.getByRole("group", { name: "Evidence path for SF-03" })).toBeVisible();
  const sf01 = page.getByRole("article", { name: /^SF-01/ });
  await expect(sf01.getByText("Not affected", { exact: true })).toBeVisible();
  await expect(page.getByRole("rowheader", { name: /VT-03/ })).toBeVisible();
  await expectAccessible(page, "analysis draft");

  // ADR-0034: every finding needs a disposition before the analysis can be sent. The page
  // says how many are done and offers no submit button; the server refuses it too.
  const review = page.getByRole("complementary", { name: "Review and evidence" });
  await expect(review.getByText(/^0 of \d+ findings dispositioned$/)).toBeVisible();
  await expect(review.getByText(/Some blocking findings have no disposition yet/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Send to review" })).toHaveCount(0);
  const base = env("LP_E2E_BASE_URL");
  const session = await (await page.request.get(`${base}/api/v1/session`)).json();
  const [, , pid, , aid] = new URL(analysisUrl).hash.split("/"); // #/projects/P/analyses/A
  const decisions = `${base}/api/v1/projects/${pid}/analyses/${aid}/decisions`;
  const refused = await page.request.post(decisions, {
    headers: { "X-CSRF-Token": session.csrf_token },
    data: { action: "submit" },
  });
  expect(refused.status()).toBe(409);
  const problem = await refused.json();
  expect(problem.code).toBe("disposition.missing");
  expect(problem.findings.length).toBeGreaterThan(0);

  // "Not relevant" needs a sentence: the error is identified in text at the field (3.3.1).
  await review.getByRole("link", { name: "Go to the findings" }).click();
  const sf03Finding = findingCard(page, "SF-03");
  await expect(sf03Finding).toBeFocused();
  await expect(sf03Finding.getByText("No disposition yet.")).toBeVisible();
  const justification = sf03Finding.getByRole("textbox", { name: /^Justification/ });
  await sf03Finding.getByRole("radio", { name: /^Not relevant/ }).check();
  await justification.fill("fine");
  await sf03Finding.getByRole("button", { name: "Record disposition" }).click();
  await expect(sf03Finding.getByText(/at least one full sentence/)).toBeVisible();
  await expect(justification).toHaveAttribute("aria-invalid", "true");
  await expect(justification).toBeFocused();
  await expectAccessible(page, "finding disposition error");
  await justification.fill("");

  // Then with the keyboard only: from the finding, Tab to the selected disposition, ArrowUp
  // selects "Change confirmed", Tab to the button and press Enter.
  await sf03Finding.focus();
  await tabTo(page, sf03Finding.getByRole("radio", { name: /^Not relevant/ }), "SF-03 disposition");
  await page.keyboard.press("ArrowUp");
  const confirmed = sf03Finding.getByRole("radio", { name: /^Change confirmed/ });
  await expect(confirmed).toBeChecked();
  await tabTo(page, sf03Finding.getByRole("button", { name: "Record disposition" }), "record");
  await page.keyboard.press("Enter");
  await expect(sf03Finding.getByText("Disposition recorded for SF-03.")).toBeVisible();
  await expect(sf03Finding.getByText(/Change confirmed, recorded by Erik Engineer/)).toBeVisible();

  // ADR-0038: the safety rule checks ran with the analysis. Every rule's check status is
  // listed, "not checked" included, and the RC-03 finding of the press edit needs a
  // disposition: an accepted deviation needs a justification of a sentence (FR-041).
  const rules = page.getByRole("table", { name: /^Check status per rule/ });
  await expect(rules.getByRole("row").filter({ hasText: "RC-01" })).toContainText("Not checked");
  await expect(rules.getByRole("row").filter({ hasText: "RC-03" })).toContainText("Checked");
  const rc03 = findingCard(page, '"SafeData".release');
  await expect(
    rc03.getByText("Safety output or safety data written outside the safety program"),
  ).toBeVisible();
  await expect(rc03.locator(".lp-severity")).toHaveText("▲ High");
  await expect(rc03.getByText("F-DB member (ProgrammingLanguage F_DB)")).toBeVisible();
  await expect(rc03.getByRole("radio", { name: /^Change confirmed/ })).toHaveCount(0);
  await rc03.getByRole("radio", { name: /^Accepted deviation/ }).check();
  await rc03.getByRole("button", { name: "Record disposition" }).click();
  await expect(rc03.getByText("Enter a justification for this disposition.")).toBeVisible();
  await expectAccessible(page, "rule finding disposition error");
  await rc03
    .getByRole("textbox", { name: /^Justification/ })
    .fill("The line sequence sets the release bit by design; the F-program checks it before use.");
  await rc03.getByRole("button", { name: "Record disposition" }).click();
  await expect(rc03.getByText(/Accepted deviation, recorded by Erik Engineer/)).toBeVisible();
  await shot(page, "m10-01-rule-finding-accepted-deviation");
  await disposeAll(page);
  await expect(review.getByText(/^(\d+) of \1 findings dispositioned$/)).toBeVisible();

  // A comment that mentions the reviewer (FR-056): plain text, in-app notification only.
  await sf03Finding
    .getByRole("textbox", { name: "Comment on SF-03" })
    .fill("@rev the release interlock now passes on either input <b>not bold</b>; see VT-03.");
  await sf03Finding.getByRole("button", { name: "Add comment" }).click();
  await expect(sf03Finding.getByText("Comment added.")).toBeVisible();
  await expect(sf03Finding.getByText("Mentioned: Rita Reviewer")).toBeVisible();
  await expect(sf03Finding.getByText(/<b>not bold<\/b>/)).toBeVisible();
  await expectAccessible(page, "analysis draft, findings dispositioned");
  await shot(page, "m9-01-findings-dispositioned");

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
  const res = await page.request.post(decisions, {
    headers: { "X-CSRF-Token": session.csrf_token },
    data: {
      action: "approve",
      reason: "Approving my own change analysis.",
      password: PASSWORD,
      statement_confirmed: true,
    },
  });
  expect(res.status()).toBe(403);
  expect((await res.json()).violations).toContain("four-eyes.author");

  // A second analysis (without a vendor list) for the keyboard-only approval below.
  await page
    .getByRole("navigation", { name: "Breadcrumb" })
    .getByRole("link", { name: "Press line 7" })
    .click();
  await page.getByLabel(/^Title/).fill(SECOND);
  await page.getByLabel(/^Old version folder/).fill("press/old");
  await page.getByLabel(/^New version folder/).fill("press/new");
  await page.getByLabel(/^Safety-function register/).fill("press/register.json");
  await page.getByLabel(/^Model hints/).fill("press/hints.json");
  await page.getByRole("button", { name: "Run analysis" }).click();
  await expect(page.getByRole("heading", { level: 2, name: new RegExp(SECOND) })).toBeVisible({
    timeout: 60_000,
  });
  await disposeAll(page);
  await page.getByRole("button", { name: "Send to review" }).click();
  await expect(page.getByText("Sent to review.")).toBeVisible();
});

test("the reviewer's dashboard shows the waiting reviews and flagged verdicts", async ({
  page,
}) => {
  await signIn(page, "rev");
  const tiles = page.locator(".lp-stats");
  await expect(tiles.locator("div", { hasText: "In review" }).locator("dd")).toHaveText("2");
  await expect(tiles.locator("div", { hasText: "Draft" }).locator("dd")).toHaveText("0");
  const waiting = page.getByRole("table", { name: "Waiting for your decision" });
  await expect(waiting.getByRole("link", { name: new RegExp(FIRST) })).toBeVisible();
  await expect(waiting.getByRole("link", { name: new RegExp(SECOND) })).toBeVisible();
  const flags = page.getByRole("table", { name: "Recently flagged safety functions" });
  await expect(flags.getByRole("rowheader", { name: /^SF-03/ })).toHaveCount(2);
  await expect(flags.getByText("Affected", { exact: true })).toHaveCount(2);
  await expectAccessible(page, "dashboard (reviewer)");
  await expectReflow(page, "dashboard (reviewer)");
  await shot(page, "m7b-01-dashboard");
  await setLanguage(page, "DE");
  await expect(page.getByRole("heading", { level: 2, name: "Übersicht" })).toBeVisible();
  await expectAccessible(page, "dashboard (reviewer) DE");
});

test("one admin set both passwords: the reviewer sets her own before approving", async ({
  page,
}) => {
  // M8 security review F-05: the admin created both accounts and so knows both passwords.
  expect(analysisUrl).not.toBe("");
  await signIn(page, "rev");
  await page.goto(analysisUrl);
  await expect(page.getByText(/one administrator set up both your account/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Approve impact analysis" })).toHaveCount(0);
  await page.getByRole("link", { name: "Account", exact: true }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Your account" })).toBeVisible();
  await expect(page.getByText(/^Your password was set by an administrator/)).toBeVisible();
  await expectAccessible(page, "own password");
  // Changed and changed back, so the later sign-ins keep the shared test password.
  const temporary = `${PASSWORD} (own)`;
  for (const [from, to] of [
    [PASSWORD, temporary],
    [temporary, PASSWORD],
  ] as const) {
    await page.getByLabel(/^Current password/).fill(from);
    await page.getByLabel(/^New password/).fill(to);
    await page.getByLabel(/^Repeat the password/).fill(to);
    await page.getByRole("button", { name: "Change password" }).click();
    await expect(page.getByText("Your password was changed.")).toBeVisible();
    await expect(page.getByLabel(/^Current password/)).toHaveValue("");
  }
  expect(await page.content()).not.toContain(temporary);
});

test("a different reviewer approves; record and approval statement download", async ({ page }) => {
  expect(analysisUrl).not.toBe("");
  await signIn(page, "rev");
  // The engineer's mention arrived as an in-app notification (FR-056).
  const bell = page.getByRole("button", { name: "Notifications, 1 unread" });
  await expect(bell).toBeVisible();
  await bell.click();
  const panel = page.getByRole("region", { name: "Notifications" });
  await expect(panel.getByText(/Erik Engineer mentioned you in a comment on CA-/)).toBeVisible();
  await expectAccessible(page, "notifications open");
  await panel.getByRole("link", { name: /^Open CA-/ }).click();
  await expect(page).toHaveURL(analysisUrl);
  await expect(page.getByRole("button", { name: "Notifications" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Approve impact analysis" })).toBeVisible();
  const review = page.getByRole("complementary", { name: "Review and evidence" });
  await expect(review.getByText(/^(\d+) of \1 findings dispositioned$/)).toBeVisible();
  await expect(findingCard(page, "SF-03").getByText(/^@rev the release interlock/)).toBeVisible();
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
  // ADR-0049: the consequence is stated before anything is signed.
  await expect(page.getByRole("dialog")).toContainText("The server signs the change record");
  expect(await axe(page, "approval confirmation dialog")).toEqual([]);
  await confirmDialog(page, "Approve and sign");
  await expect(page.getByRole("heading", { name: "Signed change record" })).toBeVisible();
  await expect(page.getByText("Approved", { exact: true }).first()).toBeVisible();
  await expect(page.getByText("Rita Reviewer (Safety approver)", { exact: true })).toBeVisible();
  await expect(page.getByText(/--approval CA-\d+\.approval\.json/)).toBeVisible();
  await expect(page.getByText(/--vendor-compare <press\/vc\.json>/)).toBeVisible();
  await expect(page.getByText("logicproof.approval/3")).toBeVisible();
  await expect(page.getByText("Dispositions bound")).toBeVisible();
  await expectAccessible(page, "analysis approved EN");
  await expectReflow(page, "analysis approved");
  await shot(page, "m7b-04-analysis-approval");

  const dir = join(env("LP_E2E_TMP"), "downloads");
  mkdirSync(dir, { recursive: true });
  const download = async (name: string, file: string): Promise<string> => {
    const [d] = await Promise.all([
      page.waitForEvent("download"),
      page.getByRole("link", { name }).click(),
    ]);
    const path = join(dir, file);
    await d.saveAs(path);
    return path;
  };
  recordPath = await download("Download change record", "record.json");
  approvalPath = await download("Download approval statement", "approval.json");
  keyPath = await download("Download public key", "server.pub");
  expect(readFileSync(keyPath, "utf8")).toBe(
    readFileSync(join(env("LP_E2E_TMP"), "keys/server.pub"), "utf8"),
  );

  await setLanguage(page, "DE");
  await expect(page.getByRole("heading", { name: "Signierter Änderungsnachweis" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Freigabeerklärung herunterladen" })).toBeVisible();
  // The first visible one: the verdict help on the page is folded (ADR-0049).
  await expect(
    page.getByText("Betroffen", { exact: true }).filter({ visible: true }).first(),
  ).toBeVisible();
  await expectAccessible(page, "analysis approved DE");
  await shot(page, "05-analysis-approved-de");
});

test("keyboard only: the reviewer signs in and approves the second analysis", async ({ page }) => {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("link", { name: "Skip to main content" })).toBeFocused();
  await tabTo(page, page.getByLabel("Username"), "username");
  await page.keyboard.type("rev");
  await tabTo(page, page.getByLabel("Password"), "password");
  await page.keyboard.type(PASSWORD);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 2, name: "Dashboard" })).toBeVisible();

  const waiting = page.getByRole("table", { name: "Waiting for your decision" });
  await expect(waiting.getByRole("row")).toHaveCount(2); // header + the second analysis
  const link = waiting.getByRole("link", { name: new RegExp(SECOND) });
  await tabTo(page, link, "waiting review link");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 2, name: new RegExp(SECOND) })).toBeVisible({
    timeout: 60_000,
  });
  // After navigation the main region has focus, so reading starts at the new page.
  await expect(page.locator("#main")).toBeFocused();

  await tabTo(page, page.getByRole("textbox", { name: /^Reason/ }).first(), "reason");
  await page.keyboard.type("Keyboard-only review: SF-03 evidence path checked, VT-03 planned.");
  await tabTo(page, page.getByRole("checkbox"), "approval statement");
  await page.keyboard.press("Space");
  await expect(page.getByRole("checkbox")).toBeChecked();
  await tabTo(page, page.getByLabel(/^Your password/), "password (re-authentication)");
  await page.keyboard.type(PASSWORD);
  await tabTo(page, page.getByRole("button", { name: "Approve impact analysis" }), "approve");
  await page.keyboard.press("Enter");
  await confirmDialogByKeyboard(page, "Approve and sign");
  await expect(page.getByRole("heading", { name: "Signed change record" })).toBeVisible();
  await expect(page.getByText("Rita Reviewer (Safety approver)", { exact: true })).toBeVisible();

  // The downloads are reachable by keyboard too.
  const dir = join(env("LP_E2E_TMP"), "downloads");
  mkdirSync(dir, { recursive: true });
  for (const [name, file] of [
    ["Download change record", "record2.json"],
    ["Download approval statement", "approval2.json"],
  ] as const) {
    await tabTo(page, page.getByRole("link", { name }), name);
    const [d] = await Promise.all([page.waitForEvent("download"), page.keyboard.press("Enter")]);
    await d.saveAs(join(dir, file));
  }
  record2Path = join(dir, "record2.json");
  approval2Path = join(dir, "approval2.json");
  await expectAccessible(page, "analysis approved by keyboard");
});

function verify(args: string[]): { status: number | null; out: string } {
  const r = spawnSync(env("LP_E2E_LOGICPROOF"), ["verify", ...args], { encoding: "utf8" });
  return { status: r.status, out: `${r.stdout}\n${r.stderr}` };
}

test("the downloaded record and approval pass logicproof verify offline", () => {
  expect(recordPath).not.toBe("");
  const press = join(env("LP_E2E_TMP"), "inputs/press");
  const inputs = [
    "--old",
    join(press, "old"),
    "--new",
    join(press, "new"),
    "--register",
    join(press, "register.json"),
    "--hints",
    join(press, "hints.json"),
  ];
  // First analysis: the vendor-compare list is bound (record-binding/2) and recomputed.
  const r = verify([
    "--pubkey",
    keyPath,
    ...inputs,
    "--vendor-compare",
    join(press, "vc.json"),
    "--approval",
    approvalPath,
    recordPath,
  ]);
  expect(r.status, r.out).toBe(0);
  expect(r.out).not.toContain("FAILED");
  for (const check of [
    "analysis.rerun",
    "vendor-compare.file",
    "vendor-compare.content",
    "approval.signature",
    "approval.record-file",
    "approval.record-hash",
    "approval.decision",
    "approval.dispositions",
    "approval.dispositions-complete",
  ]) {
    expect(r.out, check).toMatch(new RegExp(`^ok\\s+${check.replace(".", "\\.")}\\b`, "m"));
  }
  // approval/v3 (ADR-0034): v2 plus the dispositions; the statement carries the reviewer's
  // pseudonymous id and role, not the name.
  expect(r.out).toContain("logicproof.approval/3");
  expect(r.out).not.toContain("Rita Reviewer");

  // Second analysis (keyboard approval): record-binding/1 without a list.
  const r2 = verify(["--pubkey", keyPath, ...inputs, "--approval", approval2Path, record2Path]);
  expect(r2.status, r2.out).toBe(0);
  expect(r2.out).not.toContain("FAILED");

  // An approval does not fit another record.
  const wrong = verify(["--pubkey", keyPath, "--approval", approvalPath, record2Path]);
  expect(wrong.status, wrong.out).toBe(1);
  expect(wrong.out).toMatch(/^FAILED\s+approval\.record-file/m);
});

test("pages reflow at 320 CSS px (400 % zoom) without horizontal scrolling", async ({ page }) => {
  await signIn(page, "rev");
  await expectReflow(page, "dashboard");
  await page.getByRole("link", { name: "Press line 7" }).first().click();
  await expect(page.getByRole("heading", { level: 2, name: "Press line 7" })).toBeVisible();
  await expectReflow(page, "project (reviewer)");
  await page.goto(analysisUrl);
  await expect(page.getByRole("heading", { name: "Signed change record" })).toBeVisible();
  await expectReflow(page, "analysis");
  await setTheme(page, "dark");
  await expectReflow(page, "analysis (dark)");
  await setTheme(page, "light");
  await page.getByRole("button", { name: "Sign out" }).click();
  await signIn(page, "admin");
  await nav(page, "Users").click();
  await expect(page.getByRole("heading", { level: 2, name: "Users" })).toBeVisible();
  await expectReflow(page, "users");
  await nav(page, "Projects").click();
  await expectReflow(page, "projects");
  await page.getByRole("link", { name: "Press line 7" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Press line 7" })).toBeVisible();
  await expectReflow(page, "project (admin)");
});

test("a disposition changed after the approval withdraws it (FR-054)", async ({ page }) => {
  expect(analysisUrl).not.toBe("");
  await signIn(page, "rev");
  await page.goto(analysisUrl);
  await expect(page.getByRole("heading", { name: "Signed change record" })).toBeVisible();
  const sf03 = findingCard(page, "SF-03");
  await expect(page.getByText(/Changing a disposition withdraws the approval/)).toBeVisible();
  await sf03.getByRole("radio", { name: /^Not relevant/ }).check();
  await sf03
    .getByRole("textbox", { name: /^Justification/ })
    .fill("The re-test VT-03 covers this change; no further action is needed here.");
  await sf03.getByRole("button", { name: "Record disposition" }).click();
  // ADR-0049: the withdrawal is stated in a dialog before the change is sent.
  await expect(page.getByRole("dialog")).toContainText("withdraws the approval");
  await confirmDialog(page, "Change and withdraw the approval");
  await expect(sf03.getByText(/Not relevant, recorded by Rita Reviewer/)).toBeVisible();
  await expect(page.getByText("In review", { exact: true }).first()).toBeVisible();
  await expect(page.getByRole("heading", { name: "Signed change record" })).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Withdrawn approvals" })).toBeVisible();
  await expect(
    page.getByText(/^Withdrawn at .* by Rita Reviewer after a disposition changed/),
  ).toBeVisible();
  await expect(page.getByText("Approval withdrawn", { exact: true })).toBeVisible();
  await expectAccessible(page, "approval withdrawn");
  await shot(page, "m9-02-approval-withdrawn");
  await setLanguage(page, "DE");
  await expect(page.getByRole("heading", { name: "Zurückgezogene Freigaben" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Befunde und Bewertungen" })).toBeVisible();
  // ADR-0038 in German: the rule status table and the accepted deviation.
  const regeln = page.getByRole("table", { name: /^Prüfstatus je Regel/ });
  await expect(regeln.getByRole("row").filter({ hasText: "RC-01" })).toContainText("Nicht geprüft");
  await expect(
    findingCard(page, '"SafeData".release').getByText(/Akzeptierte Abweichung, erfasst von Erik/),
  ).toBeVisible();
  await expectAccessible(page, "approval withdrawn DE");
});
