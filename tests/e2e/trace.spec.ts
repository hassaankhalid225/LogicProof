// Traceability graph page (FR-055, NFR-060; ADR-0039) against the real lp-server: the graph of
// SF-03 for the press change (AND → OR in the SF-03 release interlock) computed by
// lp-analyzer, checked with axe (WCAG 2.2 AA tags) in EN and DE, light and dark, in the graph
// view and in the equivalent table view; keyboard navigation between nodes with a visible
// focus indicator; the table lists every node and connection of the graph.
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
/** Optional folder for screenshots (as in wcag22.spec.ts). */
const OUT = process.env.LP_E2E_A11Y_OUT;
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
    data: { username: "trace-eng", display_name: "Tina Trace", password: PASSWORD, admin: false },
  });
  expect(u.status(), await u.text()).toBe(201);
  const p = await admin.ctx.post("/api/v1/projects", { headers: h, data: { name: "Trace line" } });
  expect(p.status()).toBe(201);
  ids.pid = (await p.json()).id;
  const m = await admin.ctx.put(`/api/v1/projects/${ids.pid}/members/trace-eng`, {
    headers: h,
    data: { roles: ["author"] },
  });
  expect(m.status()).toBe(204);
  const eng = await session("trace-eng");
  const started = await eng.ctx.post(`/api/v1/projects/${ids.pid}/analyses`, {
    headers: { "X-CSRF-Token": eng.csrf },
    data: {
      title: "Release interlock edit (trace)",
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
});

async function signIn(page: Page): Promise<void> {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await page.getByLabel("Username").fill("trace-eng");
  await page.getByLabel("Password").fill(PASSWORD);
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

const TEXT = {
  en: {
    link: "Traceability graph of SF-03",
    heading: /Traceability graph: SF-03/,
    table: "Table",
    graph: "Graph",
    theme: { light: "Light", dark: "Dark" },
    affected: "Affected",
    details: "Element details",
  },
  de: {
    link: "Rückverfolgungsgraph von SF-03",
    heading: /Rückverfolgungsgraph: SF-03/,
    table: "Tabelle",
    graph: "Graph",
    theme: { light: "Hell", dark: "Dunkel" },
    affected: "Betroffen",
    details: "Details zum Element",
  },
} as const;

for (const locale of ["en", "de"] as const) {
  for (const theme of ["light", "dark"] as const) {
    test(`graph and table pass axe (${locale}, ${theme})`, async ({ page }) => {
      const T = TEXT[locale];
      await signIn(page);
      if (locale === "de") await page.getByRole("button", { name: "DE", exact: true }).click();
      await page.getByRole("button", { name: T.theme[theme], exact: true }).click();
      await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
      await page.goto(`${env("LP_E2E_BASE_URL")}/#/projects/${ids.pid}/analyses/${ids.aid}`);
      await page.getByRole("link", { name: T.link }).click();
      await expect(page.getByRole("heading", { level: 2, name: T.heading })).toBeVisible();
      const svg = page.getByTestId("trace-svg");
      await expect(svg).toBeVisible();

      // The changed F-block on the change path is named with its impact in words.
      const main = svg.locator('[data-node-id^="unit:"][aria-label^="SafetyMain"]');
      await expect(main).toHaveAttribute("aria-label", new RegExp(T.affected));
      await axe(page, `${locale}/${theme} graph`);

      // Keyboard: one tab stop in the graph, arrows move, focus is visible, Enter selects.
      const stop = svg.locator('[tabindex="0"]');
      await expect(stop).toHaveCount(1);
      await stop.focus();
      const ring = await stop.evaluate((el) => {
        const r = el.querySelector(".lp-trace-focus");
        return r === null ? "none" : getComputedStyle(r).stroke;
      });
      expect(ring).not.toBe("none");
      expect(ring).not.toBe("rgba(0, 0, 0, 0)");
      const before = await page.evaluate(() =>
        document.activeElement?.getAttribute("data-node-id"),
      );
      await page.keyboard.press("ArrowRight");
      const after = await page.evaluate(() => document.activeElement?.getAttribute("data-node-id"));
      expect(after).toBeTruthy();
      expect(after).not.toBe(before);
      await page.keyboard.press("Enter");
      const details = page.getByRole("region", { name: T.details });
      await expect(details.locator("dd").first()).not.toBeEmpty();
      await axe(page, `${locale}/${theme} graph with details`);
      if (OUT !== undefined) {
        await page.screenshot({ path: `${OUT}/trace-${locale}-${theme}.png`, fullPage: true });
      }

      // The table view lists every graph node and connection.
      const nodes = await svg
        .locator("[data-node-id]")
        .evaluateAll((els) => els.map((e) => e.getAttribute("data-node-id")).sort());
      const edges = await svg
        .locator("[data-edge]")
        .evaluateAll((els) => els.map((e) => e.getAttribute("data-edge")).sort());
      await page.getByRole("button", { name: T.table, exact: true }).click();
      const rows = await page
        .locator('[data-testid="trace-node-table"] tbody tr')
        .evaluateAll((els) => els.map((e) => e.getAttribute("data-node-id")).sort());
      const edgeRows = await page
        .locator('[data-testid="trace-edge-table"] tbody tr')
        .evaluateAll((els) => els.map((e) => e.getAttribute("data-edge")).sort());
      expect(rows).toEqual(nodes);
      expect(edgeRows).toEqual(edges);
      expect(nodes.length).toBeGreaterThan(3);
      await axe(page, `${locale}/${theme} table`);

      // X switches back to the graph.
      await page.locator("h2").first().click();
      await page.keyboard.press("x");
      await expect(svg).toBeVisible();
      await expect(page.getByRole("button", { name: T.graph, exact: true })).toHaveAttribute(
        "aria-pressed",
        "true",
      );
    });
  }
}

// ADR-0039 follow-up: at common desktop widths every node (with its focus ring) is fully
// inside the visible graph frame and inside the SVG drawing, without horizontal scrolling.
for (const width of [1280, 1440]) {
  test(`no node is clipped at ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 1000 });
    await signIn(page);
    await page.goto(
      `${env("LP_E2E_BASE_URL")}/#/projects/${ids.pid}/analyses/${ids.aid}/trace/SF-03`,
    );
    const svg = page.getByTestId("trace-svg");
    await expect(svg).toBeVisible();
    const out = await page.evaluate(() => {
      const frame = document.querySelector(".lp-trace-scroll") as HTMLElement;
      const f = frame.getBoundingClientRect();
      const inner = {
        left: f.left + frame.clientLeft,
        top: f.top + frame.clientTop,
        right: f.left + frame.clientLeft + frame.clientWidth,
        bottom: f.top + frame.clientTop + frame.clientHeight,
      };
      const s = (
        document.querySelector('[data-testid="trace-svg"]') as SVGSVGElement
      ).getBoundingClientRect();
      const bad: string[] = [];
      const nodes = [...document.querySelectorAll("[data-node-id]")];
      for (const n of nodes) {
        const r = n.getBoundingClientRect();
        const id = n.getAttribute("data-node-id");
        const box = `${r.left.toFixed(1)}..${r.right.toFixed(1)} x ${r.top.toFixed(1)}..${r.bottom.toFixed(1)}`;
        if (
          r.left < inner.left ||
          r.right > inner.right ||
          r.top < inner.top ||
          r.bottom > inner.bottom
        ) {
          bad.push(
            `${id} ${box} outside frame ${inner.left}..${inner.right} x ${inner.top}..${inner.bottom}`,
          );
        }
        if (r.left < s.left || r.right > s.right || r.top < s.top || r.bottom > s.bottom) {
          bad.push(`${id} ${box} outside svg ${s.left}..${s.right} x ${s.top}..${s.bottom}`);
        }
      }
      return {
        bad,
        count: nodes.length,
        scrolls: frame.scrollWidth > frame.clientWidth + 1,
      };
    });
    expect(out.count).toBeGreaterThan(3);
    expect(out.bad).toEqual([]);
    expect(out.scrolls, "the graph frame scrolls horizontally").toBe(false);
    if (OUT !== undefined) {
      await page.screenshot({ path: `${OUT}/trace-${width}.png`, fullPage: true });
    }
  });
}

test("an unknown safety function is reported, not shown as empty", async ({ page }) => {
  await signIn(page);
  await page.goto(
    `${env("LP_E2E_BASE_URL")}/#/projects/${ids.pid}/analyses/${ids.aid}/trace/SF-99`,
  );
  await expect(
    page.getByText("This analysis has no traceability graph for this safety function."),
  ).toBeVisible();
  await axe(page, "unknown function");
});
