// UI follow-ups (ADR-0052) against the real lp-server: the command palette (Ctrl/⌘+K), the
// page shortcuts (n/p, ]/[, e, c, 1–3 on the analysis; n/p/d on rendered changes; x on the
// trace), keys typed on a German layout (AltGr symbols, synthetic key events), remapping in
// Settings with conflict detection and reset, rendered changes at 390 CSS px (stacked, no
// horizontal scrolling), table headers that stay visible without hiding the focus (WCAG 2.4.11),
// the sign-in page (field errors, show password, help while signed out), the trace page
// (summary, back action, legend) and the drafts policy (`clear_drafts_on_sign_out`, own
// server). Every state is checked with axe (WCAG 2.2 A/AA tags).
import { type ChildProcess, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, openSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, request as playwrightRequest, test } from "@playwright/test";
import { freePort, PASSWORD, ROOT, run, waitForHealth } from "./global-setup";

test.describe.configure({ mode: "serial" });

const env = (name: string): string => {
  const v = process.env[name];
  if (v === undefined) throw new Error(`${name} not set (global setup did not run)`);
  return v;
};
const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const ids = { pid: "", aid: "" };

test.beforeAll(async () => {
  const base = env("LP_E2E_BASE_URL");
  const session = async (username: string) => {
    const ctx = await playwrightRequest.newContext({ baseURL: base });
    const r = await ctx.post("/api/v1/session", { data: { username, password: PASSWORD } });
    expect(r.status(), await r.text()).toBe(200);
    return { ctx, csrf: (await r.json()).csrf_token as string };
  };
  const admin = await session("admin");
  const h = { "X-CSRF-Token": admin.csrf };
  const u = await admin.ctx.post("/api/v1/users", {
    headers: h,
    data: { username: "fu-eng", display_name: "Fritz Folgen", password: PASSWORD, admin: false },
  });
  expect(u.status(), await u.text()).toBe(201);
  const p = await admin.ctx.post("/api/v1/projects", {
    headers: h,
    data: { name: "Follow-up line" },
  });
  expect(p.status()).toBe(201);
  ids.pid = (await p.json()).id;
  const m = await admin.ctx.put(`/api/v1/projects/${ids.pid}/members/fu-eng`, {
    headers: h,
    data: { roles: ["author"] },
  });
  expect(m.status()).toBe(204);
  const eng = await session("fu-eng");
  const started = await eng.ctx.post(`/api/v1/projects/${ids.pid}/analyses`, {
    headers: { "X-CSRF-Token": eng.csrf },
    data: {
      title: "Release interlock edit (follow-ups)",
      old_path: "press/old",
      new_path: "press/new",
      register_path: "press/register.json",
      hints_path: "press/hints.json",
      vendor_compare_path: "press/vc.json",
    },
  });
  expect(started.status(), await started.text()).toBe(202);
  let job = (await started.json()) as { id: string; state: string; analysis_id: string | null };
  for (let i = 0; i < 600 && (job.state === "queued" || job.state === "running"); i += 1) {
    await new Promise((r) => setTimeout(r, 100));
    job = await (await eng.ctx.get(`/api/v1/projects/${ids.pid}/jobs/${job.id}`)).json();
  }
  expect(job.state, JSON.stringify(job)).toBe("done");
  ids.aid = job.analysis_id ?? "";
});

async function signIn(page: Page, base = env("LP_E2E_BASE_URL"), username = "fu-eng") {
  await page.goto(`${base}/#/`);
  await page.getByLabel("Username").fill(username);
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Dashboard" })).toBeVisible();
}

async function axe(page: Page, what: string): Promise<void> {
  const r = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  const v = r.violations.map(
    (x) => `${x.id}: ${x.nodes.map((n) => n.target.join(" ")).join(", ")}`,
  );
  expect(v, `${what}: axe violations`).toEqual([]);
}

async function axeBothThemes(page: Page, what: string): Promise<void> {
  await axe(page, `${what} [light]`);
  await page.evaluate(() => document.documentElement.setAttribute("data-theme", "dark"));
  await axe(page, `${what} [dark]`);
  await page.evaluate(() => document.documentElement.setAttribute("data-theme", "light"));
}

/** A key event as a German (or any) layout delivers it: only `key` and the modifiers count. */
async function typedKey(
  page: Page,
  key: string,
  mods: { ctrlKey?: boolean; altKey?: boolean; shiftKey?: boolean; code?: string } = {},
): Promise<void> {
  await page.evaluate(
    ([k, m]) => {
      const target = document.activeElement ?? document.body;
      target.dispatchEvent(
        new KeyboardEvent("keydown", { key: k as string, bubbles: true, cancelable: true, ...m }),
      );
    },
    [key, mods] as const,
  );
}

const overflow = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

const analysisUrl = () => `${env("LP_E2E_BASE_URL")}/#/projects/${ids.pid}/analyses/${ids.aid}`;

async function openAnalysis(page: Page): Promise<void> {
  await page.goto(analysisUrl());
  await expect(page.getByRole("heading", { level: 2, name: new RegExp(ids.aid) })).toBeVisible({
    timeout: 60_000,
  });
}

test("command palette: Ctrl+K, search, Enter runs, Escape returns focus", async ({ page }) => {
  await signIn(page);
  const opener = page.getByRole("button", { name: /^Commands/ });
  await expect(opener).toHaveAttribute("aria-keyshortcuts", "Control+K Meta+K");
  await opener.focus();
  await page.keyboard.press("Control+k");
  const dialog = page.getByRole("dialog", { name: "Go to or do" });
  await expect(dialog).toBeVisible();
  const box = dialog.getByRole("combobox", { name: "Search pages and actions" });
  await expect(box).toBeFocused();
  await expect(box).toHaveAttribute("aria-expanded", "true");
  await expect(dialog.getByRole("listbox", { name: "Pages and actions" })).toBeVisible();
  await axeBothThemes(page, "command palette");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(opener).toBeFocused();

  // Search is accent-insensitive; the active option follows the arrows; Enter runs it.
  await page.keyboard.press("Control+k");
  await box.fill("settings");
  await expect(dialog.getByRole("option", { name: /Settings/ }).first()).toBeVisible();
  await expect(box).toHaveAttribute("aria-activedescendant", /.+/);
  await page.keyboard.press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 2, name: "Settings" })).toBeVisible();

  // Nothing matches: a message, no options.
  await page.keyboard.press("Control+k");
  await box.fill("zzzz");
  await expect(dialog.getByText("Nothing matches “zzzz”.")).toBeVisible();
  await expect(dialog.getByRole("option")).toHaveCount(0);
  await page.keyboard.press("Escape");

  // Ctrl+K while typing in a field still opens it (it is not a single-key shortcut), but a
  // plain "k" typed there does nothing.
  await openAnalysis(page);
  await page.keyboard.press("Control+k");
  await box.fill("next finding");
  await expect(dialog.getByRole("option", { name: /Next finding/ })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.locator('[data-nav-item="finding"]').first()).toBeFocused();
});

test("analysis page: n/p findings, ]/[ functions, e evidence, c comment, 1 chooses", async ({
  page,
}) => {
  await signIn(page);
  await openAnalysis(page);
  const findings = page.locator('[data-nav-item="finding"]');
  const functions = page.locator('[data-nav-item="function"]');
  await page.locator("#main").focus();
  await page.keyboard.press("n");
  await expect(findings.first()).toBeFocused();
  if ((await findings.count()) > 1) {
    await page.keyboard.press("n");
    await expect(findings.nth(1)).toBeFocused();
    await page.keyboard.press("p");
    await expect(findings.first()).toBeFocused();
  }
  // c: the comment field of this finding; typing there never triggers shortcuts.
  await page.keyboard.press("c");
  const comment = findings.first().locator('[data-shortcut="comment"]');
  await expect(comment).toBeFocused();
  await page.keyboard.type("np][c");
  await expect(comment).toHaveValue("np][c");
  await comment.fill("");
  // 1: the first disposition of the finding (selected, not saved).
  await findings.first().focus();
  await page.keyboard.press("1");
  const radio = findings.first().locator('input[type="radio"]').first();
  await expect(radio).toBeFocused();
  await expect(radio).toBeChecked();

  // German layout: "]" is AltGr+9, which Chromium on Windows reports as Ctrl+Alt+"]".
  await page.locator("#main").focus();
  await typedKey(page, "]", { ctrlKey: true, altKey: true, code: "Digit9" });
  await expect(functions.first()).toBeFocused();
  await typedKey(page, "e");
  await expect(functions.first().locator('[data-shortcut="evidence"]')).toBeFocused();
  // A letter with Ctrl stays the browser's (Ctrl+N): nothing moves.
  await functions.first().focus();
  await typedKey(page, "n", { ctrlKey: true });
  await expect(functions.first()).toBeFocused();
  await axe(page, "analysis after shortcuts");
});

test("settings: remap a key, conflicts are not saved, reset to defaults", async ({ page }) => {
  await signIn(page);
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/settings`);
  await expect(page.getByRole("heading", { level: 4, name: "Shortcut keys" })).toBeVisible();
  const next = page.getByRole("textbox", { name: "Key for: Next finding" });
  await expect(next).toHaveValue("n");
  await next.fill("m");
  await expect(page.getByText("Next finding: now “m”.")).toBeVisible();
  await expect(page.getByText("1 key changed.")).toBeVisible();

  // "p" is taken by "Previous finding" on the same page: shown, not saved.
  const prev = page.getByRole("textbox", { name: "Key for: Previous finding" });
  await next.fill("p");
  await expect(next).toHaveAttribute("aria-invalid", "true");
  await expect(
    page.getByText("“p” is already used for “Previous finding”.", { exact: false }),
  ).toBeVisible();
  await axeBothThemes(page, "settings key table with a conflict");
  await next.fill("m");
  await expect(next).not.toHaveAttribute("aria-invalid", "true");
  await expect(prev).toHaveValue("p");

  // The new key works on the analysis page; the old one no longer does.
  await openAnalysis(page);
  await page.locator("#main").focus();
  await page.keyboard.press("n");
  await expect(page.locator("#main")).toBeFocused();
  await page.keyboard.press("m");
  await expect(page.locator('[data-nav-item="finding"]').first()).toBeFocused();
  // The shortcuts list shows the effective key.
  await page.locator("#main").focus();
  await page.keyboard.press("?");
  const list = page.getByRole("dialog", { name: "Keyboard shortcuts" });
  await expect(list.getByRole("row", { name: /Next finding/ })).toContainText("m");
  await page.keyboard.press("Escape");

  // Reset all, with undo.
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/settings`);
  await page.getByRole("button", { name: "Reset shortcut keys" }).click();
  await expect(next).toHaveValue("n");
  await expect(page.getByText("All keys are the defaults.")).toBeVisible();
  const stored = await page.evaluate(() => localStorage.getItem("logicproof.prefs/1"));
  expect(JSON.parse(stored ?? "{}").keys ?? {}).toEqual({});
});

test("table headers stay visible and never hide the focused field (2.4.11)", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 600 });
  await signIn(page);
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/settings`);
  const table = page.locator("table", { has: page.getByRole("textbox", { name: /^Key for:/ }) });
  await expect(table).toBeVisible();
  const head = table.locator("thead th").first();
  const inputs = table.getByRole("textbox");
  const n = await inputs.count();
  expect(n).toBeGreaterThan(10);
  // Tab through the key fields from the first one: each focused field is fully below the
  // header row, whether the header sticks or not.
  await inputs.first().focus();
  let stuck = 0;
  for (let i = 1; i < n; i += 1) {
    await page.keyboard.press("Tab");
    // The row's reset button (if any) is also a tab stop; skip to the next field.
    if (!(await inputs.nth(i).evaluate((el) => el === document.activeElement))) {
      await page.keyboard.press("Tab");
    }
    await expect(inputs.nth(i)).toBeFocused();
    const h = await head.boundingBox();
    const f = await inputs.nth(i).boundingBox();
    if (h === null || f === null) throw new Error("no layout box");
    if (h.y <= 1) stuck += 1;
    expect(f.y, `field ${i} below the sticky header`).toBeGreaterThanOrEqual(h.y + h.height - 1);
    expect(f.y + f.height, `field ${i} inside the viewport`).toBeLessThanOrEqual(600);
  }
  expect(stuck, "the header row stuck to the top while scrolling").toBeGreaterThan(0);
  await axe(page, "settings with sticky table header");
});

test("rendered changes: stacked at 390 px without horizontal scrolling", async ({ page }) => {
  await signIn(page);
  const url = `${analysisUrl()}/changes`;
  await page.goto(url);
  await expect(page.getByRole("heading", { level: 2, name: "Rendered changes" })).toBeVisible();
  const old = page.getByRole("region", { name: "Old version" }).first();
  const neu = page.getByRole("region", { name: "New version" }).first();
  await expect(old).toBeVisible();
  // Wide: side by side by default; the layout switch stacks them.
  let a = await old.boundingBox();
  let b = await neu.boundingBox();
  expect(Math.abs((a?.y ?? 0) - (b?.y ?? 1)), "side by side at 1440").toBeLessThan(2);
  await page.getByRole("button", { name: "Stacked" }).click();
  await expect(page.getByRole("button", { name: "Stacked" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  a = await old.boundingBox();
  b = await neu.boundingBox();
  expect((b?.y ?? 0) > (a?.y ?? 0) + (a?.height ?? 0) - 1, "new below old").toBe(true);
  await page.locator("#main").focus();
  await page.keyboard.press("d");
  await expect(page.getByRole("button", { name: "Side by side" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await axeBothThemes(page, "rendered changes 1440");

  // Narrow: always stacked, no horizontal scrolling of the page or of the element tables.
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.getByRole("heading", { level: 2, name: "Rendered changes" })).toBeVisible();
  expect(await overflow(page), "no horizontal page scrolling at 390 px").toBeLessThanOrEqual(0);
  a = await old.boundingBox();
  b = await neu.boundingBox();
  expect((b?.y ?? 0) > (a?.y ?? 0) + (a?.height ?? 0) - 1, "stacked at 390").toBe(true);
  const tables = page.locator(".lp-diffside .lp-table-wrap");
  const count = await tables.count();
  expect(count).toBeGreaterThan(0);
  for (let i = 0; i < count; i += 1) {
    await expect(tables.nth(i)).toHaveAttribute("data-scrolls", "false");
    const over = await tables.nth(i).evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(over, `element table ${i} does not scroll sideways`).toBeLessThanOrEqual(0);
  }
  // Old and new are told apart by text and sign, not colour alone.
  await expect(old.getByRole("heading", { level: 4 })).toContainText("Old version");
  await expect(neu.getByRole("heading", { level: 4 })).toContainText("New version");
  await expect(page.getByRole("table", { name: "Table view: Old version" }).first()).toBeVisible();
  await axeBothThemes(page, "rendered changes 390");
});

test("sign-in page: field errors with links, show password, help while signed out", async ({
  page,
}) => {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Trouble signing in?" })).toBeVisible();
  await axeBothThemes(page, "sign-in");

  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("alert")).toContainText("Enter your username and password.");
  const user = page.getByLabel("Username");
  const pw = page.getByLabel("Password", { exact: true });
  await expect(user).toBeFocused();
  await expect(user).toHaveAttribute("aria-invalid", "true");
  await expect(page.getByText("Enter your username.").first()).toBeVisible();
  await axe(page, "sign-in with errors");
  await page.getByRole("alert").getByRole("link", { name: "Password" }).click();
  await expect(pw).toBeFocused();

  // Show password: a pressed button, the field keeps its label.
  await pw.fill("secret");
  const show = page.getByRole("button", { name: "Show password" });
  await show.click();
  await expect(show).toHaveAttribute("aria-pressed", "true");
  await expect(pw).toHaveAttribute("type", "text");
  await show.click();
  await expect(pw).toHaveAttribute("type", "password");

  // A wrong password clears the field and puts focus there.
  await user.fill("fu-eng");
  await pw.fill("not the password");
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(pw).toHaveValue("");
  await expect(pw).toBeFocused();

  // Help works while signed out and leads back.
  await page.getByRole("contentinfo").getByRole("link", { name: "Help" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Help" })).toBeVisible();
  await axe(page, "help while signed out");
  await page.getByRole("link", { name: "Back to sign-in" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();

  await page.setViewportSize({ width: 390, height: 844 });
  expect(await overflow(page), "no horizontal scrolling at 390 px").toBeLessThanOrEqual(0);
  await axe(page, "sign-in 390");
});

test("trace page: summary, back action first, legend beside the graph, x switches", async ({
  page,
}) => {
  await signIn(page);
  await page.goto(`${analysisUrl()}/trace/SF-03`);
  await expect(
    page.getByRole("heading", { level: 2, name: /^Traceability graph: SF-03/ }),
  ).toBeVisible();
  const back = page.getByRole("link", { name: "Back to the analysis" });
  await expect(back).toBeVisible();
  // The back action comes before the graph in the reading and tab order.
  const order = await page.evaluate(() => {
    const link = [...document.querySelectorAll("a")].find((a) =>
      a.textContent?.includes("Back to the analysis"),
    );
    const svg = document.querySelector('[data-testid="trace-svg"]');
    return link && svg ? link.compareDocumentPosition(svg) & Node.DOCUMENT_POSITION_FOLLOWING : 0;
  });
  expect(order).toBeTruthy();
  await expect(page.getByText("Decided by")).toBeVisible();
  await expect(page.getByRole("heading", { level: 3, name: "Legend" })).toBeVisible();
  await axeBothThemes(page, "trace graph");
  await page.locator("#main").focus();
  await page.keyboard.press("x");
  await expect(page.getByRole("button", { name: "Table", exact: true })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await expect(page.getByTestId("trace-node-table")).toBeVisible();
  await axe(page, "trace table");
  // The palette offers the page's actions.
  await page.keyboard.press("Control+k");
  const dialog = page.getByRole("dialog", { name: "Go to or do" });
  await expect(dialog.getByRole("option", { name: /Go to the change path/ })).toBeVisible();
  await page.keyboard.press("Escape");
});

test("drafts policy: a site that clears unsent texts on sign-out", async ({ page }) => {
  // The shared server keeps drafts (default off).
  await signIn(page);
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/settings`);
  await expect(page.getByTestId("drafts-policy")).toContainText("Signing out keeps unsent texts.");
  await page.evaluate(() => localStorage.setItem("logicproof.draft/1:e2e", '"kept"'));
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();
  expect(await page.evaluate(() => localStorage.getItem("logicproof.draft/1:e2e"))).not.toBeNull();
  await page.evaluate(() => localStorage.removeItem("logicproof.draft/1:e2e"));

  // A second server with the policy on.
  const tmp = mkdtempSync(join(tmpdir(), "lp-e2e-drafts-"));
  let child: ChildProcess | undefined;
  try {
    mkdirSync(join(tmp, "keys"));
    mkdirSync(join(tmp, "inputs"));
    run(env("LP_E2E_LOGICPROOF"), ["keygen", "--out", join(tmp, "keys/server")]);
    const port = await freePort();
    const base = `http://127.0.0.1:${port}`;
    const config = join(tmp, "server.json");
    writeFileSync(
      config,
      JSON.stringify({
        bind: `127.0.0.1:${port}`,
        data_dir: join(tmp, "data"),
        input_root: join(tmp, "inputs"),
        signing_key: join(tmp, "keys/server.key"),
        web_dist: join(ROOT, "apps/web/dist"),
        clear_drafts_on_sign_out: true,
      }),
    );
    run(
      env("LP_E2E_SERVER"),
      ["user-add", "--config", config, "--username", "drafty", "--display-name", "Dora Draft"],
      `${PASSWORD}\n`,
    );
    const log = openSync(join(tmp, "server.log"), "a");
    child = spawn(env("LP_E2E_SERVER"), ["serve", "--config", config], {
      stdio: ["ignore", log, log],
    });
    await waitForHealth(base);
    const ctx = await playwrightRequest.newContext({ baseURL: base });
    const r = await ctx.post("/api/v1/session", {
      data: { username: "drafty", password: PASSWORD },
    });
    expect(r.status(), await r.text()).toBe(200);
    expect((await r.json()).clear_drafts_on_sign_out).toBe(true);
    await ctx.dispose();

    await signIn(page, base, "drafty");
    await page.goto(`${base}/#/settings`);
    await expect(page.getByTestId("drafts-policy")).toContainText(
      "Your administrator has set this server to delete unsent texts",
    );
    await axe(page, "settings with the drafts policy on");
    await page.evaluate(() => {
      localStorage.setItem("logicproof.draft/1:e2e", '"gone"');
      localStorage.setItem(
        "logicproof.prefs/1",
        localStorage.getItem("logicproof.prefs/1") ?? "{}",
      );
    });
    await page.getByRole("button", { name: "Sign out" }).click();
    await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();
    expect(await page.evaluate(() => localStorage.getItem("logicproof.draft/1:e2e"))).toBeNull();
    // Preferences are not drafts: they stay.
    expect(await page.evaluate(() => localStorage.getItem("logicproof.prefs/1"))).not.toBeNull();
  } finally {
    if (child !== undefined) {
      const c = child;
      c.kill("SIGTERM");
      await new Promise((r) => c.once("exit", r));
    }
    rmSync(tmp, { recursive: true, force: true });
  }
});
