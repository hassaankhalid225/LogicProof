// Scripted WCAG 2.2 AA pass (ADR-0027 condition 1, ADR-0030 condition 5) and the vendor
// reconciliation on the analysis page (WEB-09). Self-contained: it creates its own accounts,
// project and analysis through the API, with a second "new" version that changes a standard
// block and a second F-block, and a typed vendor-compare list that matches one block, names a
// block that is not in the export and carries equal collective signatures. That gives every
// reconciliation status except "no one-to-one match" (covered by a Vitest test).
//
// What it checks, per page and state: keyboard-only walkthrough (tab order, visible focus,
// focus not obscured, no trap, skip link), names/roles/states from the accessibility tree,
// headings and landmarks, target size (2.5.8), reflow and zoom (1.4.4, 1.4.10), text
// spacing (1.4.12), forced colours, reduced motion, dark theme, language of parts, live
// regions, accessible authentication (paste into password fields), focus after actions.
// It is not a substitute for a pass with a real screen reader (NVDA, JAWS, VoiceOver):
// docs/user-guide/ACCESSIBILITY_REVIEW.md lists what remains.
import { cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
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

/** A confirmation dialog (ADR-0049) by keyboard: from Cancel, Tab to the confirm button, Enter. */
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
// The text-spacing and text-zoom checks inject a user style sheet; the app's strict CSP
// (style-src 'self') would block it, as it blocks a text-spacing bookmarklet. Browser
// extensions and user style sheets are not subject to the page's CSP.
test.use({ bypassCSP: true });

const env = (name: string): string => {
  const v = process.env[name];
  if (v === undefined) throw new Error(`${name} not set (global setup did not run)`);
  return v;
};

/** Optional folder for evidence: accessibility-tree snapshots, the report and screenshots. */
const OUT = process.env.LP_E2E_A11Y_OUT;
const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const REV_PW = `${PASSWORD} (rev, own)`;
const report: Record<string, unknown> = {};
/** Record findings without failing (used once to measure the state before the fixes). */
const REPORT_ONLY = process.env.LP_E2E_A11Y_REPORT_ONLY !== undefined;
const findings: string[] = [];

function note(key: string, value: unknown): void {
  report[key] = value;
  if (OUT !== undefined) {
    mkdirSync(OUT, { recursive: true });
    writeFileSync(join(OUT, "report.json"), `${JSON.stringify(report, null, 2)}\n`);
  }
}

/** One WCAG check: a failure is recorded in the report and fails the test (softly). */
function check(ok: boolean, msg: string): void {
  if (!ok) {
    findings.push(msg);
    note("findings", findings);
  }
  if (!REPORT_ONLY) expect.soft(ok, msg).toBe(true);
}

function none(list: string[], msg: string): void {
  if (list.length === 0) check(true, msg);
  for (const x of list) check(false, `${msg}: ${x}`);
}

/** A check written as a Playwright assertion (short timeout). */
async function holds(fn: () => Promise<unknown>, msg: string): Promise<void> {
  try {
    await fn();
    check(true, msg);
  } catch (e) {
    check(false, `${msg} (${String(e).split("\n")[0]})`);
  }
}

async function shot(page: Page, name: string, fullPage = true): Promise<void> {
  if (OUT === undefined) return;
  mkdirSync(OUT, { recursive: true });
  await page.screenshot({ path: join(OUT, `${name}.png`), fullPage });
}

// ---------------------------------------------------------------- set-up through the API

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

const ids = { pid: "", aid: "", aid2: "" };

async function runAnalysis(eng: Session, title: string, vendor: string | null): Promise<string> {
  const started = await call(eng, "POST", `/projects/${ids.pid}/analyses`, {
    title,
    old_path: "press/old",
    new_path: "press/new-wide",
    register_path: "press/register.json",
    hints_path: "press/hints.json",
    vendor_compare_path: vendor,
  });
  expect(started.status, JSON.stringify(started.body)).toBe(202);
  let job = started.body as { id: string; state: string; analysis_id: string | null };
  for (let i = 0; i < 600 && (job.state === "queued" || job.state === "running"); i += 1) {
    await new Promise((r) => setTimeout(r, 100));
    job = await (await eng.ctx.get(`/api/v1/projects/${ids.pid}/jobs/${job.id}`)).json();
  }
  expect(job.state, JSON.stringify(job)).toBe("done");
  const aid = job.analysis_id ?? "";
  // ADR-0034: every finding needs a disposition before submission.
  const detail = await (await eng.ctx.get(`/api/v1/projects/${ids.pid}/analyses/${aid}`)).json();
  for (const f of detail.findings as {
    id: string;
    allowed: string[];
    justification_required: string[];
  }[]) {
    const kind = f.allowed.includes("confirmed") ? "confirmed" : "not-relevant";
    const r = await call(
      eng,
      "PUT",
      `/projects/${ids.pid}/analyses/${aid}/findings/${f.id}/disposition`,
      f.justification_required.includes(kind)
        ? {
            kind,
            justification: "Checked with the engineer: the block is generated by the system.",
          }
        : { kind },
    );
    expect(r.status, JSON.stringify(r.body)).toBe(200);
  }
  expect(
    (
      await call(eng, "POST", `/projects/${ids.pid}/analyses/${aid}/decisions`, {
        action: "submit",
      })
    ).status,
  ).toBe(200);
  return aid;
}

test.beforeAll(async () => {
  // A wider change: SF-03's interlock (F-block, listed), LockLogic (F-block, not listed) and
  // the standard block Line (outside the f-blocks filter).
  const press = join(env("LP_E2E_TMP"), "inputs/press");
  const wide = join(press, "new-wide");
  cpSync(join(press, "new"), wide, { recursive: true });
  const edit = (file: string, from: string, to: string) => {
    const p = join(wide, file);
    const before = readFileSync(p, "utf8");
    const after = before.replace(from, to);
    if (after === before) throw new Error(`fixture changed: ${file}`);
    writeFileSync(p, after);
  };
  edit(
    "safety/LockLogic.s7dcl",
    "#lock := #closed AND NOT #auto;",
    "#lock := #closed OR NOT #auto;",
  );
  edit("blocks/Line.scl", '"Cell".running := #rec.enable;', '"Cell".running := NOT #rec.enable;');
  writeFileSync(
    join(press, "vc-wide.json"),
    `${JSON.stringify({
      schema: "logicproof.vendor-compare/1",
      source: "TIA compare editor, offline/offline, typed from the printout (E2E)",
      filter: "f-blocks",
      changed: [{ name: "SafetyMain", note: "shown as different" }, { name: "F_SysGen_7" }],
      collective_signature_old: "16#1A2B_3C4D",
      collective_signature_new: "16#1a2b3c4d",
    })}\n`,
  );

  const admin = await login("admin");
  for (const [username, display_name] of [
    ["a11y-eng", "Emil Engineer-Long-Display-Name"],
    ["a11y-rev", "Rosa Reviewer"],
  ]) {
    const r = await call(admin, "POST", "/users", {
      username,
      display_name,
      password: PASSWORD,
      admin: false,
    });
    expect(r.status, JSON.stringify(r.body)).toBe(201);
  }
  const p = await call(admin, "POST", "/projects", { name: "A11y line" });
  expect(p.status).toBe(201);
  ids.pid = (p.body as { id: string }).id;
  for (const [u, roles] of [
    ["a11y-eng", ["author"]],
    ["a11y-rev", ["safety-approver"]],
  ] as const) {
    expect((await call(admin, "PUT", `/projects/${ids.pid}/members/${u}`, { roles })).status).toBe(
      204,
    );
  }
  // F-05: the reviewer sets her own password so one administrator does not control both.
  const rev = await login("a11y-rev");
  const pw = await call(rev, "PUT", "/session/password", {
    current_password: PASSWORD,
    new_password: REV_PW,
  });
  expect(pw.status, JSON.stringify(pw.body)).toBe(204);
  const eng = await login("a11y-eng");
  ids.aid = await runAnalysis(
    eng,
    "Interlock, lock logic and line changes (reconciliation)",
    "press/vc-wide.json",
  );
  ids.aid2 = await runAnalysis(eng, "Same change without a vendor list", null);
});

// ---------------------------------------------------------------- page helpers

async function signIn(page: Page, username: string, password = PASSWORD): Promise<void> {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await page.getByLabel("Username").fill(username);
  await page.getByLabel("Password").fill(password);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Dashboard" })).toBeVisible();
}

async function openAnalysis(page: Page, aid = ids.aid): Promise<void> {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/projects/${ids.pid}/analyses/${aid}`);
  await expect(page.getByRole("heading", { level: 2, name: new RegExp(aid) })).toBeVisible();
}

type Stop = {
  desc: string;
  ring: boolean;
  forcedRing: boolean;
  obscured: boolean;
  inViewport: boolean;
};

/**
 * Tabs through the whole page from the top (keyboard only). Every stop must show a focus
 * indicator, be inside the viewport and not be covered by another element (2.4.7, 2.4.11);
 * the walk must come back to the start (no keyboard trap, 2.1.2) after reaching every
 * tabbable element (2.1.1). Returns the tab order for the report.
 */
async function walk(page: Page, label: string, forced = false): Promise<string[]> {
  // Let layout-dependent state settle after a viewport change (scrolling table regions).
  await page.evaluate(
    () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))),
  );
  // Start the sequential focus order at the top of the document: a temporary, focusable
  // element before everything else takes focus and is removed after the first Tab.
  await page.evaluate(() => {
    window.scrollTo(0, 0);
    const start = document.createElement("span");
    start.tabIndex = -1;
    start.id = "lp-walk-start";
    document.body.prepend(start);
    start.focus();
  });
  const tabbable = await page.evaluate(() => {
    const sel =
      'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]):not([hidden]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])';
    // A group of radio buttons is one tab stop (arrow keys move within it): count each
    // named group once.
    const groups = new Set<string>();
    return Array.from(document.querySelectorAll<HTMLElement>(sel)).filter((el) => {
      const r = el.getBoundingClientRect();
      const cs = getComputedStyle(el);
      if (el instanceof HTMLInputElement && el.type === "radio" && el.name !== "") {
        if (groups.has(el.name)) return false;
        groups.add(el.name);
      }
      return (
        (r.width > 0 || r.height > 0 || el.classList.contains("lp-skip")) &&
        cs.visibility !== "hidden" &&
        el.closest("details:not([open]) > :not(summary)") === null
      );
    }).length;
  });
  const stops: Stop[] = [];
  const seen = new Set<string>();
  for (let i = 0; i < 400; i += 1) {
    await page.keyboard.press("Tab");
    if (i === 0) await page.evaluate(() => document.getElementById("lp-walk-start")?.remove());
    const s = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement | null;
      if (el === null || el === document.body) return null;
      const r = el.getBoundingClientRect();
      const cs = getComputedStyle(el);
      const name = (el.getAttribute("aria-label") ?? el.textContent ?? "")
        .trim()
        .replace(/\s+/g, " ")
        .slice(0, 60);
      const idx = Array.from(document.querySelectorAll("*")).indexOf(el);
      const desc = `${el.tagName.toLowerCase()}${el.id ? `#${el.id}` : ""}[${idx}] ${name || el.getAttribute("name") || (el as HTMLInputElement).type || ""}`;
      const ring =
        (cs.outlineStyle !== "none" && Number.parseFloat(cs.outlineWidth) >= 1) ||
        cs.boxShadow !== "none";
      const forcedRing = cs.outlineStyle !== "none" && Number.parseFloat(cs.outlineWidth) >= 1;
      const cx = Math.min(Math.max(r.left + r.width / 2, 0), window.innerWidth - 1);
      const cy = Math.min(Math.max(r.top + Math.min(r.height, 20) / 2, 0), window.innerHeight - 1);
      const hit = document.elementFromPoint(cx, cy);
      const obscured =
        hit !== null &&
        hit !== el &&
        !el.contains(hit) &&
        !hit.contains(el) &&
        !(hit instanceof HTMLLabelElement && hit.control === el);
      const inViewport =
        r.bottom > 0 && r.top < window.innerHeight && r.right > 0 && r.left < window.innerWidth;
      return { desc, ring, forcedRing, obscured, inViewport };
    });
    if (s === null) break; // back at the document: the walk went round
    if (seen.has(s.desc)) break;
    seen.add(s.desc);
    stops.push(s);
  }
  const bad = stops.filter((s) => !(forced ? s.forcedRing : s.ring) || s.obscured || !s.inViewport);
  none(
    bad.map(
      (s) =>
        `${s.desc} ring=${forced ? s.forcedRing : s.ring} obscured=${s.obscured} inViewport=${s.inViewport}`,
    ),
    `${label}: focus visible, not obscured (2.4.7, 2.4.11)`,
  );
  check(
    stops.length >= tabbable,
    `${label}: ${stops.length} tab stops reach all ${tabbable} tabbable elements, no trap (2.1.1, 2.1.2)`,
  );
  const first = stops[0]?.desc ?? "";
  check(
    /skip|Zum Inhalt|Zum Hauptinhalt/i.test(first),
    `${label}: the first tab stop is the skip link (2.4.1), got ${first}`,
  );
  return stops.map((s) => s.desc);
}

/** Accessibility tree as an ARIA snapshot; every control must have a name (4.1.2). */
async function tree(page: Page, name: string): Promise<void> {
  const snap = await page.locator("body").ariaSnapshot();
  if (OUT !== undefined) {
    mkdirSync(join(OUT, "aria"), { recursive: true });
    writeFileSync(join(OUT, "aria", `${name}.yaml`), snap);
  }
  const unnamed = snap
    .split("\n")
    .filter((l) =>
      /^\s*- (button|link|textbox|checkbox|combobox|radio|switch|tab)\s*(\[|:|$)/.test(l),
    );
  none(unnamed, `${name}: every control has an accessible name (4.1.2)`);
}

/** One h1 (product), headings without skipped levels, landmarks present (1.3.1, 2.4.6). */
async function structure(page: Page, name: string): Promise<void> {
  const r = await page.evaluate(() => {
    const hs = Array.from(document.querySelectorAll("h1, h2, h3, h4, h5, h6")).filter(
      (h) => (h as HTMLElement).offsetParent !== null || h.closest("details") === null,
    );
    const levels = hs.map((h) => Number(h.tagName[1]));
    const skips: string[] = [];
    for (let i = 1; i < levels.length; i += 1) {
      const prev = levels[i - 1] ?? 1;
      const cur = levels[i] ?? 1;
      if (cur > prev + 1)
        skips.push(`${hs[i - 1]?.textContent} (h${prev}) → ${hs[i]?.textContent} (h${cur})`);
    }
    const outside = Array.from(
      document.body.querySelectorAll("p, h1, h2, h3, h4, table, form, ul, ol, dl"),
    )
      .filter(
        (el) =>
          el.closest(
            "header, main, footer, nav, aside, [role=region], [role=banner], [role=main], [role=contentinfo]",
          ) === null,
      )
      .map((el) => el.tagName);
    return {
      h1: levels.filter((l) => l === 1).length,
      h2: levels.filter((l) => l === 2).length,
      skips,
      main: document.querySelectorAll("main").length,
      banner: Array.from(document.querySelectorAll("header")).filter(
        (h) => h.parentElement?.closest("main, article, aside, nav, section") === null,
      ).length,
      footer: Array.from(document.querySelectorAll("footer")).filter(
        (h) => h.parentElement?.closest("main, article, aside, nav, section") === null,
      ).length,
      outside,
      lang: document.documentElement.lang,
      title: document.title,
    };
  });
  note(`structure:${name}`, r);
  check(r.h1 === 1 && r.h2 >= 1, `${name}: one h1 and an h2 (1.3.1), got ${r.h1}/${r.h2}`);
  none(r.skips, `${name}: no skipped heading levels (1.3.1)`);
  check(
    r.main === 1 && r.banner === 1 && r.footer === 1,
    `${name}: main, banner, contentinfo landmarks (1.3.1)`,
  );
  none(r.outside, `${name}: content inside landmarks`);
  check(/· LogicProof$/.test(r.title), `${name}: page title (2.4.2): ${r.title}`);
}

/**
 * 2.5.8 target size (minimum): every pointer target is at least 24 × 24 CSS px, or a 24 px
 * circle on its centre does not touch another target or its circle (spacing exception), or
 * it is a link inside a sentence (inline exception).
 */
async function targets(page: Page, name: string): Promise<void> {
  const bad = await page.evaluate(() => {
    const els = Array.from(
      document.querySelectorAll<HTMLElement>(
        'a[href], button, input:not([type="hidden"]), select, textarea, summary, label[for]',
      ),
    ).filter((el) => {
      const r = el.getBoundingClientRect();
      return r.width > 0 && r.height > 0 && !el.classList.contains("lp-skip");
    });
    const inline = (el: HTMLElement) => {
      if (el.tagName !== "A") return false;
      const block = el.closest("p, li, dd, td, th");
      if (block === null) return false;
      const text = (block.textContent ?? "").replace(el.textContent ?? "", "").trim();
      return text.length > 0;
    };
    const boxes = els.map((el) => ({ el, r: el.getBoundingClientRect() }));
    const out: string[] = [];
    for (const { el, r } of boxes) {
      if (r.width >= 24 && r.height >= 24) continue;
      if (inline(el)) continue;
      // A label that activates a control counts with the control (equivalent target).
      if (el instanceof HTMLLabelElement) continue;
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      const clash = boxes.some(({ el: o, r: q }) => {
        if (o === el || o.contains(el) || el.contains(o)) return false;
        if (o instanceof HTMLLabelElement && o.control === el) return false;
        // distance from this centre to the other target's rectangle
        const dx = Math.max(q.left - cx, 0, cx - q.right);
        const dy = Math.max(q.top - cy, 0, cy - q.bottom);
        return Math.hypot(dx, dy) < 12;
      });
      if (clash) {
        out.push(
          `${el.tagName.toLowerCase()} "${(el.getAttribute("aria-label") ?? el.textContent ?? "").trim().slice(0, 40)}" ${Math.round(r.width)}×${Math.round(r.height)}`,
        );
      }
    }
    return out;
  });
  none(bad, `${name}: targets at least 24 × 24 px or spaced (2.5.8)`);
}

/** No horizontal scrolling of the page; nothing cut off by `overflow: hidden` (1.4.10, 1.4.12). */
async function noOverflow(page: Page, name: string): Promise<void> {
  const r = await page.evaluate(() => {
    const doc = document.documentElement;
    const clipped = Array.from(document.querySelectorAll<HTMLElement>("body *"))
      .filter((el) => {
        if (el.classList.contains("lp-visually-hidden") || el.closest(".lp-visually-hidden"))
          return false;
        const cs = getComputedStyle(el);
        const hides = (v: string) => v === "hidden" || v === "clip";
        if (!hides(cs.overflowX) && !hides(cs.overflowY)) return false;
        return el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1;
      })
      .map((el) => `${el.tagName.toLowerCase()}.${el.className}`);
    const wide = Array.from(document.querySelectorAll<HTMLElement>("body *"))
      .filter((el) => el.closest(".lp-table-wrap") === null && !el.closest(".lp-visually-hidden"))
      .filter((el) => el.getBoundingClientRect().right > doc.clientWidth + 1)
      .map((el) => `${el.tagName.toLowerCase()}.${el.className}`)
      .slice(0, 8);
    return { scroll: doc.scrollWidth - doc.clientWidth, clipped, wide };
  });
  check(
    r.scroll <= 0,
    `${name}: no horizontal scrolling (1.4.10), ${r.scroll}px; ${r.wide.join(", ")}`,
  );
  none(r.clipped, `${name}: no clipped content (1.4.4, 1.4.12)`);
}

/** WCAG 1.4.12 text spacing (the W3C test values). */
const TEXT_SPACING = `* { line-height: 1.5 !important; letter-spacing: 0.12em !important; word-spacing: 0.16em !important; }
p, li, dd, dt, td, th, label, legend, summary { margin-bottom: 2em !important; }`;

async function axe(page: Page, name: string): Promise<void> {
  const r = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  none(
    r.violations.map(
      (v) => `${v.id} ${v.help} ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`,
    ),
    `${name}: axe WCAG 2.2 A/AA`,
  );
}

/** Every page check at the current state. */
async function audit(page: Page, name: string): Promise<void> {
  await structure(page, name);
  await tree(page, name);
  await targets(page, name);
  note(`taborder:${name}`, await walk(page, name));
  await axe(page, name);
}

/** Zoom, text spacing, forced colours and dark theme for the current page. */
async function variants(page: Page, name: string): Promise<void> {
  const size = page.viewportSize() ?? { width: 1440, height: 1000 };
  // 200 % and 400 % browser zoom of a 1280 × 1024 window (CSS px).
  for (const [w, h, z] of [
    [640, 512, "200"],
    [320, 256, "400"],
  ] as const) {
    await page.setViewportSize({ width: w, height: h });
    await noOverflow(page, `${name} @${z}%`);
    await walk(page, `${name} @${z}%`);
    // At this width tables may scroll inside their wrapper: the wrapper must then be
    // reachable by keyboard (axe scrollable-region-focusable, 2.1.1).
    await axe(page, `${name} @${z}%`);
  }
  await page.setViewportSize(size);
  // 200 % text-only zoom (1.4.4).
  await page.addStyleTag({ content: "html { font-size: 200% !important; }" }).then(async (h) => {
    await noOverflow(page, `${name} text 200%`);
    await h.evaluate((n) => (n as Element).remove());
  });
  // Text spacing at 1280 and 320 px (1.4.12).
  const spacing = await page.addStyleTag({ content: TEXT_SPACING });
  await noOverflow(page, `${name} text spacing`);
  await page.setViewportSize({ width: 320, height: 640 });
  await noOverflow(page, `${name} text spacing @320`);
  await page.setViewportSize(size);
  await spacing.evaluate((n) => (n as Element).remove());
  // Forced colours (Windows high contrast): focus must use an outline, not only a shadow.
  await page.emulateMedia({ forcedColors: "active" });
  await walk(page, `${name} forced-colors`, true);
  await page.emulateMedia({ forcedColors: "none" });
}

// ---------------------------------------------------------------- tests

test("reconciliation with the vendor compare is shown on the analysis page (WEB-09)", async ({
  page,
}) => {
  await signIn(page, "a11y-rev", REV_PW);
  await openAnalysis(page);
  const section = page.getByRole("region", { name: "Reconciliation with the vendor compare" });
  await expect(section).toBeVisible();
  // Who typed it: the authenticated author.
  await expect(
    section.getByText(
      "Emil Engineer-Long-Display-Name (the signed-in author; recorded by the server)",
    ),
  ).toBeVisible();
  // Each status with its blocks.
  for (const [group, block] of [
    ["Only in the vendor list", "F_SysGen_7"],
    ["Only in LogicProof", "LockLogic"],
    ["Collective F-signature differs", "collective F-signature"],
    ["Matched", "SafetyMain"],
    ["Out of scope", "Line"],
  ] as const) {
    const g = section.getByRole("region", { name: new RegExp(`^${group}`) });
    await expect(g, group).toBeVisible();
    await expect(g.getByText(block, { exact: true })).toBeVisible();
  }
  // What it means for the reviewer, and the binding into the record.
  await expect(
    page.getByText(/LogicProof and the typed vendor compare list differ in 3 places/),
  ).toBeVisible();
  await expect(section.getByText(/record-binding\/2/)).toBeVisible();
  await expect(
    section.getByRole("region", { name: "How the change record binds this list" }),
  ).toBeVisible();
  // The banner's button takes keyboard focus to the section.
  await page.getByRole("button", { name: "Show the reconciliation" }).click();
  await expect(page.locator("#recon-title")).toBeFocused();
  await shot(page, "analysis-reconciliation", false);
  await section.screenshot({
    path: OUT === undefined ? undefined : join(OUT, "reconciliation-section.png"),
  });
  await axe(page, "analysis reconciliation");
  // German, marked for review.
  await page.getByRole("button", { name: "DE", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Abgleich mit dem Herstellervergleich" }),
  ).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "de");
  await axe(page, "analysis reconciliation DE");
  if (OUT !== undefined)
    await page
      .getByRole("region", { name: "Abgleich mit dem Herstellervergleich" })
      .screenshot({ path: join(OUT, "reconciliation-section-de.png") });
  // Without a list the page says that nothing was reconciled.
  await page.getByRole("button", { name: "EN", exact: true }).click();
  await openAnalysis(page, ids.aid2);
  await expect(page.getByText(/No vendor compare list was given for this analysis/)).toBeVisible();
});

test("login, keyboard and assistive-technology checks (WCAG 2.2 AA)", async ({ page }) => {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();
  await audit(page, "login");
  await variants(page, "login");
  await shot(page, "login");
  // Accessible authentication (3.3.8): paste works in the password field; autocomplete is set.
  // (Headless Chromium has no system clipboard: a cancelable paste event must not be
  // cancelled by the page, and text inserted as a paste would insert it must arrive.)
  for (const field of ["Username", "Password"]) {
    const blocked = await page.getByLabel(field).evaluate((el) => {
      const e = new ClipboardEvent("paste", {
        bubbles: true,
        cancelable: true,
        clipboardData: new DataTransfer(),
      });
      el.dispatchEvent(e);
      return e.defaultPrevented;
    });
    check(!blocked, `login: paste is not blocked in ${field} (3.3.8)`);
  }
  await page.getByLabel("Password").focus();
  await page.keyboard.insertText(PASSWORD);
  await holds(
    () => expect(page.getByLabel("Password")).toHaveValue(PASSWORD, { timeout: 2000 }),
    "login: pasted text arrives in the password field (3.3.8)",
  );
  await holds(
    () =>
      expect(page.getByLabel("Username")).toHaveAttribute("autocomplete", "username", {
        timeout: 1000,
      }),
    "login: autocomplete username (1.3.5)",
  );
  await holds(
    () =>
      expect(page.getByLabel("Password")).toHaveAttribute("autocomplete", "current-password", {
        timeout: 1000,
      }),
    "login: autocomplete current-password (1.3.5)",
  );
  // An empty field is identified (3.3.1) and the error is announced (4.1.3).
  await page.getByLabel("Password").fill("");
  await page.getByRole("button", { name: "Sign in" }).click();
  await holds(
    () =>
      expect(page.getByRole("alert")).toContainText("Enter your username and password.", {
        timeout: 2000,
      }),
    "login: error announced (4.1.3)",
  );
  await holds(
    () =>
      expect(page.getByLabel("Username")).toHaveAttribute("aria-invalid", "true", {
        timeout: 1000,
      }),
    "login: empty field marked invalid (3.3.1)",
  );
  // After signing in, focus is on the new page's main region, not lost on the body.
  await page.getByLabel("Username").fill("a11y-rev");
  await page.getByLabel("Password").fill(REV_PW);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 2, name: "Dashboard" })).toBeVisible();
  await holds(
    () => expect(page.locator("#main")).toBeFocused({ timeout: 2000 }),
    "login: focus on main after signing in (2.4.3)",
  );
});

test("every page passes the scripted checks in light, dark, zoom, spacing and forced colours", async ({
  page,
}) => {
  await signIn(page, "a11y-rev", REV_PW);
  await audit(page, "dashboard");
  await variants(page, "dashboard");
  await page
    .getByRole("navigation", { name: "Main" })
    .getByRole("link", { name: "Projects" })
    .click();
  await expect(page.getByRole("heading", { level: 2, name: "Projects" })).toBeVisible();
  await audit(page, "projects");
  await variants(page, "projects");
  await page.getByRole("link", { name: "A11y line" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "A11y line" })).toBeVisible();
  await audit(page, "project (analysis list)");
  await variants(page, "project (analysis list)");
  await openAnalysis(page);
  await shot(page, "analysis-top", false);
  // Long evidence paths and every <details> opened.
  await page.evaluate(() => {
    for (const d of Array.from(document.querySelectorAll("details"))) d.open = true;
  });
  await audit(page, "analysis (in review, reviewer)");
  await variants(page, "analysis (in review, reviewer)");
  // Rendered changes (ADR-0035): each drawing is an image with a table of the same content.
  await page.getByRole("link", { name: "Show rendered changes" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Rendered changes" })).toBeVisible();
  await expect(page.getByRole("table", { name: "Table view" }).first()).toBeVisible();
  await audit(page, "rendered changes");
  await variants(page, "rendered changes");
  await openAnalysis(page);
  await page.getByRole("button", { name: "Dark", exact: true }).click();
  await audit(page, "analysis (dark)");
  await shot(page, "analysis-dark", false);
  await page.emulateMedia({ forcedColors: "active" });
  await shot(page, "analysis-forced-colors-dark", false);
  await page.emulateMedia({ forcedColors: "none" });
  await page.getByRole("button", { name: "Light", exact: true }).click();
  await page.getByRole("link", { name: "Account", exact: true }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Your account" })).toBeVisible();
  await audit(page, "password");
  await variants(page, "password");
  // DE: language of the page (3.1.1) and of English engine text (3.1.2).
  await page.getByRole("button", { name: "DE", exact: true }).click();
  await openAnalysis(page);
  await expect(page.locator("html")).toHaveAttribute("lang", "de");
  const untagged = await page.evaluate(
    () =>
      Array.from(document.querySelectorAll(".lp-reason span:last-child, .lp-recon [lang]")).filter(
        (e) => e.closest("[lang=en]") === null,
      ).length,
  );
  check(untagged === 0, `analysis DE: English engine text marked lang=en (3.1.2), ${untagged} not`);
  await audit(page, "analysis DE");
  await page.getByRole("button", { name: "EN", exact: true }).click();
  // Sign out: focus goes to the sign-in page's main region.
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();
  await holds(
    () => expect(page.locator("#main")).toBeFocused({ timeout: 2000 }),
    "sign out: focus on main (2.4.3)",
  );

  await signIn(page, "admin");
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Users" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Users" })).toBeVisible();
  await audit(page, "users (admin)");
  await variants(page, "users (admin)");
  await shot(page, "users");
  // Missing fields are named and marked (3.3.1).
  await page.getByRole("button", { name: "Add user" }).click();
  await holds(
    () => expect(page.getByRole("alert")).toContainText("Username", { timeout: 2000 }),
    "users: the missing field is named (3.3.1)",
  );
  await holds(
    () =>
      expect(page.getByLabel(/^Username/)).toHaveAttribute("aria-invalid", "true", {
        timeout: 1000,
      }),
    "users: the missing field is marked invalid (3.3.1)",
  );
  // An action keeps focus on its button (no focus loss after the list reloads).
  const disable = page.getByRole("button", { name: "Disable: a11y-eng" });
  await disable.focus();
  await page.keyboard.press("Enter");
  // ADR-0049: disabling is confirmed; the dialog is checked too, then focus returns.
  await axe(page, "confirmation dialog (disable account)");
  await confirmDialogByKeyboard(page, "Disable the account");
  await holds(
    () =>
      expect(page.getByRole("button", { name: "Enable: a11y-eng" })).toBeFocused({ timeout: 2000 }),
    "users: focus stays on the action button (2.4.3)",
  );
  await page.getByRole("button", { name: "Enable: a11y-eng" }).press("Enter");
  await expect(page.getByRole("button", { name: "Disable: a11y-eng" })).toBeVisible();
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/projects/${ids.pid}`);
  await expect(page.getByRole("heading", { level: 2, name: "A11y line" })).toBeVisible();
  await audit(page, "project (admin, members)");
  await variants(page, "project (admin, members)");
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/projects/P-9999`);
  await expect(page.getByRole("alert")).toBeVisible();
  await audit(page, "error (project not found)");
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/nowhere`);
  await expect(page.getByRole("heading", { level: 2, name: "Page not found" })).toBeVisible();
  await audit(page, "not found");
});

test("reduced motion and forced colours: states stay visible", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  const reduced = await page
    .getByRole("button", { name: "Sign in" })
    .evaluate((b) => getComputedStyle(b).transitionDuration);
  check(reduced === "0s", `reduced motion: no transitions (2.3.3 advisory), got ${reduced}`);
  const smooth = await page.evaluate(
    () => getComputedStyle(document.documentElement).scrollBehavior,
  );
  check(smooth !== "smooth", "reduced motion: no smooth scrolling");
  // Pressed toggle buttons (language, theme) differ from unpressed ones in forced colours.
  await page.emulateMedia({ forcedColors: "active" });
  const look = (name: string) =>
    page.getByRole("button", { name, exact: true }).evaluate((b) => {
      const cs = getComputedStyle(b);
      return `${cs.backgroundColor}|${cs.color}|${cs.borderTopWidth}|${cs.outlineStyle}|${cs.textDecorationLine}`;
    });
  const [on, off] = [await look("Light"), await look("Dark")];
  check(
    on !== off,
    `forced colours: pressed toggle differs from unpressed (1.4.1, 4.1.2 visible state): ${on} vs ${off}`,
  );
  await shot(page, "login-forced-colors", false);
  await page.emulateMedia({ forcedColors: "none" });
});

test("keyboard approval: error summary, focus after the decision, password manager field", async ({
  page,
}) => {
  await signIn(page, "a11y-rev", REV_PW);
  await openAnalysis(page);
  const approve = page.getByRole("button", { name: "Approve impact analysis" });
  // The form has a username field for password managers (3.3.8), hidden from view.
  await holds(
    () =>
      expect(page.locator('form input[autocomplete="username"]')).toHaveCount(1, { timeout: 1000 }),
    "approval: username field for password managers (3.3.8)",
  );
  // Submitting empty: the error summary takes focus and links to each field (3.3.1, 3.3.3).
  await approve.focus();
  await page.keyboard.press("Enter");
  const summary = page.locator(".lp-error-summary");
  await holds(
    () => expect(summary).toBeFocused({ timeout: 2000 }),
    "approval: error summary takes focus (3.3.1)",
  );
  await holds(
    () =>
      expect(page.getByRole("textbox", { name: /^Reason/ }).first()).toHaveAttribute(
        "aria-invalid",
        "true",
        { timeout: 1000 },
      ),
    "approval: reason marked invalid (3.3.1)",
  );
  await holds(async () => {
    await summary
      .getByRole("link", { name: /reason is too short/ })
      .press("Enter", { timeout: 1000 });
    await expect(page.getByRole("textbox", { name: /^Reason/ }).first()).toBeFocused({
      timeout: 1000,
    });
  }, "approval: error links to its field (3.3.3)");
  await page
    .getByRole("textbox", { name: /^Reason/ })
    .first()
    .focus();
  await page.keyboard.type(
    "Reconciliation differences checked with the engineer: F_SysGen_7 is system-generated.",
  );
  // A wrong password: the reason stays (3.3.7 redundant entry), the password is cleared.
  await page.getByRole("checkbox", { name: /I have reviewed/ }).check();
  await page.getByLabel(/^Your password/).fill("not my password at all");
  await approve.press("Enter");
  await confirmDialogByKeyboard(page, "Approve and sign");
  await expect(summary).toContainText("The password is not correct.");
  await holds(
    () => expect(summary).toBeFocused({ timeout: 2000 }),
    "approval: server error summary takes focus",
  );
  await holds(
    () =>
      expect(page.getByRole("textbox", { name: /^Reason/ }).first()).toHaveValue(/F_SysGen_7/, {
        timeout: 1000,
      }),
    "approval: reason kept after an error (3.3.7)",
  );
  await expect(page.getByLabel(/^Your password/)).toHaveValue("");
  await page.getByLabel(/^Your password/).fill(REV_PW);
  await shot(page, "approval-form-errors", false);
  await approve.press("Enter");
  await confirmDialogByKeyboard(page, "Approve and sign");
  await expect(page.getByRole("heading", { name: "Signed change record" })).toBeVisible();
  // Focus is not lost on the body after the form disappears: it is on the confirmation
  // (it moves there after the render that shows the confirmation, so wait briefly for it).
  const focusedText = () =>
    page.evaluate(() =>
      document.activeElement === null || document.activeElement === document.body
        ? "(body)"
        : (document.activeElement.textContent ?? ""),
    );
  await expect
    .poll(focusedText, { timeout: 2000 })
    .toContain("Approved. The signed change record was created.")
    .catch(() => undefined);
  const active = await focusedText();
  check(
    active.includes("Approved. The signed change record was created."),
    `approval: focus on the confirmation after the form closes (2.4.3), got "${active.slice(0, 40)}"`,
  );
  // The approval card shows each account's history with the administrator chain (ADR-0032).
  await holds(
    () =>
      expect(page.getByText(/administrators in control:/).first()).toBeVisible({ timeout: 1000 }),
    "approval card: administrator chain shown",
  );
  await shot(page, "approval-card", false);
  await audit(page, "analysis (approved)");
});
