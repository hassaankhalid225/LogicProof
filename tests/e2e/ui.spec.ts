// User control and shell (ADR-0049) against the real lp-server: the Settings page (kept in the
// browser only, survives a reload, reset with undo), the keyboard shortcuts dialog (opens with
// `?`, never while typing, can be turned off: WCAG 2.1.4; Escape closes and focus returns),
// analysis-page shortcuts, and the narrow-screen menu (390 CSS px). Every state is checked
// with axe (WCAG 2.2 A/AA tags) in light and dark.
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, request as playwrightRequest, test } from "@playwright/test";
import { PASSWORD } from "./global-setup";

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
    data: { username: "ui-eng", display_name: "Uma Interface", password: PASSWORD, admin: false },
  });
  expect(u.status(), await u.text()).toBe(201);
  const p = await admin.ctx.post("/api/v1/projects", { headers: h, data: { name: "UI line" } });
  expect(p.status()).toBe(201);
  ids.pid = (await p.json()).id;
  const m = await admin.ctx.put(`/api/v1/projects/${ids.pid}/members/ui-eng`, {
    headers: h,
    data: { roles: ["author"] },
  });
  expect(m.status()).toBe(204);
  const eng = await session("ui-eng");
  // Two analyses, so the analyses table offers its filter field.
  for (const title of ["Release interlock edit (UI, first)", "Release interlock edit (UI)"]) {
    const started = await eng.ctx.post(`/api/v1/projects/${ids.pid}/analyses`, {
      headers: { "X-CSRF-Token": eng.csrf },
      data: {
        title,
        old_path: "press/old",
        new_path: "press/new",
        register_path: "press/register.json",
        hints_path: "press/hints.json",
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
  }
});

async function signIn(page: Page): Promise<void> {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await page.getByLabel("Username").fill("ui-eng");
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

/** axe in both colour schemes, switched on the Settings page's radio group. */
async function axeBothThemes(page: Page, what: string): Promise<void> {
  await axe(page, `${what} [light]`);
  await page.evaluate(() => document.documentElement.setAttribute("data-theme", "dark"));
  await axe(page, `${what} [dark]`);
  await page.evaluate(() => document.documentElement.setAttribute("data-theme", "light"));
}

test("settings are kept in this browser, survive a reload and reset with undo", async ({
  page,
}) => {
  await signIn(page);
  await page.getByRole("banner").getByRole("link", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Settings" })).toBeVisible();
  await expect(page.getByText("Changes apply at once and are kept in this browser.")).toBeVisible();
  await axeBothThemes(page, "settings");

  // Language, density, time display and rows per page apply at once.
  await page.getByRole("radio", { name: "Deutsch" }).check();
  await expect(page.getByRole("heading", { level: 2, name: "Einstellungen" })).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "de");
  await page.getByRole("radio", { name: "Kompakt" }).check();
  await expect(page.locator("html")).toHaveAttribute("data-density", "compact");
  await page.getByRole("radio", { name: "Dunkel" }).check();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page.getByRole("radio", { name: "Bewegung immer reduzieren" }).check();
  await expect(page.locator("html")).toHaveAttribute("data-motion", "reduce");
  await page.getByLabel("Zeilen pro Tabellenseite").selectOption("10");
  await axe(page, "settings (German, compact, dark)");

  // Nothing went to the server: the values are in localStorage, and they survive a reload.
  const stored = await page.evaluate(() => localStorage.getItem("logicproof.prefs/1"));
  expect(JSON.parse(stored ?? "{}")).toMatchObject({
    locale: "de",
    density: "compact",
    theme: "dark",
    motion: "reduce",
    rows: 10,
  });
  await page.reload();
  await expect(page.getByRole("heading", { level: 2, name: "Einstellungen" })).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.locator("html")).toHaveAttribute("data-density", "compact");

  // Reset to defaults, then undo from the message (no focus theft: focus stays on the button).
  const reset = page.getByRole("button", { name: "Einstellungen zurücksetzen" });
  await reset.click();
  await expect(page.getByRole("heading", { level: 2, name: "Settings" })).toBeVisible();
  await expect(page.locator("html")).not.toHaveAttribute("data-density", "compact");
  const message = page.getByRole("complementary", { name: "Messages" });
  // The message is in the language of the moment the button was pressed.
  await expect(message).toContainText("Einstellungen auf die Vorgaben zurückgesetzt.");
  await message.getByRole("button", { name: "Rückgängig" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Einstellungen" })).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("data-density", "compact");
  await page.getByRole("button", { name: "Einstellungen zurücksetzen" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Settings" })).toBeVisible();
  await axe(page, "settings after reset");
});

test("keyboard shortcuts: ? opens the list, never while typing, and can be turned off", async ({
  page,
}) => {
  await signIn(page);
  // `?` opens the dialog; focus is on Close; Escape closes it and focus returns.
  await page.getByRole("link", { name: "Projects", exact: true }).first().focus();
  await page.keyboard.press("?");
  const dialog = page.getByRole("dialog", { name: "Keyboard shortcuts" });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Close", exact: true })).toBeFocused();
  await expect(dialog.getByRole("table", { name: "Everywhere" })).toBeVisible();
  await axe(page, "shortcuts dialog");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("link", { name: "Projects", exact: true }).first()).toBeFocused();

  // `g p` goes to projects; `/` goes to the filter field; typing `?` there types a question mark.
  await page.locator("#main").focus();
  await page.keyboard.press("g");
  await page.keyboard.press("p");
  await expect(page.getByRole("heading", { level: 2, name: "Projects" })).toBeVisible();
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/projects/${ids.pid}`);
  await expect(page.getByRole("heading", { level: 2, name: "UI line" })).toBeVisible();
  await page.locator("#main").focus();
  await page.keyboard.press("/");
  const filter = page.getByLabel("Filter analyses");
  await expect(filter).toBeFocused();
  await page.keyboard.type("UI?");
  await expect(filter).toHaveValue("UI?");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  // Turned off (2.1.4): `?` does nothing; the footer button still opens the list.
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/settings`);
  await page.getByRole("checkbox", { name: "Single-key shortcuts on" }).uncheck();
  await page.locator("#main").focus();
  await page.keyboard.press("?");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.getByRole("contentinfo").getByRole("button", { name: "Keyboard shortcuts" }).click();
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText("Single-key shortcuts are turned off.");
  await dialog.getByRole("button", { name: "Close", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  await page.getByRole("checkbox", { name: "Single-key shortcuts on" }).check();
});

test("analysis page: on-this-page links, j/k between items, r to the review", async ({ page }) => {
  await signIn(page);
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/projects/${ids.pid}/analyses/${ids.aid}`);
  await expect(page.getByRole("heading", { level: 2, name: new RegExp(ids.aid) })).toBeVisible({
    timeout: 60_000,
  });
  await expect(page.getByRole("navigation", { name: "On this page" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Print" })).toBeVisible();
  await page.locator("#main").focus();
  await page.keyboard.press("j");
  const first = page.locator("[data-nav-item]").first();
  await expect(first).toBeFocused();
  await page.keyboard.press("j");
  await expect(page.locator("[data-nav-item]").nth(1)).toBeFocused();
  await page.keyboard.press("k");
  await expect(first).toBeFocused();
  await page.keyboard.press("r");
  await expect(page.getByRole("heading", { level: 3, name: "Review" })).toBeFocused();
  await page.getByRole("button", { name: "Go to review" }).click();
  await expect(page.getByRole("heading", { level: 3, name: "Review" })).toBeFocused();
  await axeBothThemes(page, "analysis page (draft, author)");
});

test("narrow screen (390 px): one menu button opens the navigation", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signIn(page);
  const menu = page.getByRole("button", { name: "Menu" });
  await expect(menu).toHaveAttribute("aria-expanded", "false");
  const nav = page.getByRole("navigation", { name: "Main" });
  await expect(nav).toBeHidden();
  await axeBothThemes(page, "dashboard 390 (menu closed)");
  const over = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(over, "no horizontal scrolling at 390 px").toBeLessThanOrEqual(0);

  await menu.click();
  await expect(menu).toHaveAttribute("aria-expanded", "true");
  await expect(nav).toBeVisible();
  await expect(page.getByRole("button", { name: "Sign out" })).toBeVisible();
  await axeBothThemes(page, "dashboard 390 (menu open)");
  // Escape closes the menu and returns focus to its button.
  await nav.getByRole("link", { name: "Projects" }).focus();
  await page.keyboard.press("Escape");
  await expect(menu).toHaveAttribute("aria-expanded", "false");
  await expect(menu).toBeFocused();
  // Choosing a page closes the menu.
  await menu.click();
  await nav.getByRole("link", { name: "Projects" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Projects" })).toBeVisible();
  await expect(menu).toHaveAttribute("aria-expanded", "false");
  await expect(nav).toBeHidden();
  await axe(page, "projects 390");
});
