// Display cap of the traceability graph (ADR-0045 follow-up, ADR-0047) against the real
// lp-server: a SYNTHETIC copy of the press project whose standard block `Line` reads 300
// extra input tags into the safety DB (both versions; the new version has the AND → OR edit
// in SF-03's release interlock), so SF-03's graph has more elements than the page shows
// (250). The page must say so in EN and DE, with the numbers of the API answer, and still
// show the evidence: the changed F-block and every affected element. Checked with axe.
import { cpSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, request as playwrightRequest, test } from "@playwright/test";
import { PASSWORD, ROOT } from "./global-setup";

test.describe.configure({ mode: "serial" });

const env = (name: string): string => {
  const v = process.env[name];
  if (v === undefined) throw new Error(`${name} not set (global setup did not run)`);
  return v;
};
const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
/** Extra input tags read on SF-03's path (> the 250-element cap). */
const WIDE = 300;
const ids = { pid: "", aid: "" };

interface TraceNode {
  id: string;
  impact: string;
  on_path: boolean;
  changes: unknown[];
}
interface TraceAnswer {
  function: { nodes: TraceNode[] };
  truncated?: {
    node_limit: number;
    nodes_total: number;
    nodes_shown: number;
    edges_total: number;
    edges_shown: number;
    hidden_nodes: { affected: number; unknown: number; none: number };
  };
}
let answer: TraceAnswer | undefined;

/** The wide project: `wide/old`, `wide/new` under the server's input root. */
function writeWideProject(inputs: string): void {
  const wide = join(inputs, "wide");
  if (existsSync(wide)) return;
  const fixture = join(ROOT, "crates/lp-safety/tests/projects/press");
  const tags = Array.from(
    { length: WIDE },
    (_, i) =>
      `      <SW.Tags.PlcTag ID="${i + 1}" CompositionName="Tags"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%I${100 + Math.floor(i / 8)}.${i % 8}</LogicalAddress><Name>wide_${i}</Name></AttributeList></SW.Tags.PlcTag>\n`,
  ).join("");
  const table = `<?xml version="1.0" encoding="utf-8"?>
<!-- SYNTHETIC LogicProof E2E fixture (display cap). Not a TIA Portal export. -->
<Document>
  <Engineering version="V19" />
  <SW.Tags.PlcTagTable ID="0">
    <AttributeList><Name>Wide</Name></AttributeList>
    <ObjectList>
${tags}    </ObjectList>
  </SW.Tags.PlcTagTable>
</Document>
`;
  // Several statements of 50 operands each (the release flag ANDed with every wide tag).
  const statements: string[] = [];
  for (let c = 0; c < WIDE; c += 50) {
    const operands = Array.from({ length: 50 }, (_, i) => `"wide_${c + i}"`).join(" AND ");
    statements.push(`\t"SafeData".release := "SafeData".release AND ${operands};\n`);
  }
  for (const side of ["old", "new"]) {
    const dir = join(wide, side);
    cpSync(fixture, dir, { recursive: true });
    writeFileSync(join(dir, "PLC tags/Wide.xml"), table);
    const line = join(dir, "blocks/Line.scl");
    const src = readFileSync(line, "utf8");
    const out = src.replace("END_FUNCTION_BLOCK", `${statements.join("")}END_FUNCTION_BLOCK`);
    if (out === src) throw new Error("press fixture changed: Line.scl not extended");
    writeFileSync(line, out);
  }
  const main = join(wide, "new/safety/SafetyMain.s7dcl");
  const before = readFileSync(main, "utf8");
  const after = before.replace(
    '"SafeData".out := #Enable AND "SafeData".release;',
    '"SafeData".out := #Enable OR "SafeData".release;',
  );
  if (after === before) throw new Error("press fixture changed: modification not applied");
  writeFileSync(main, after);
}

test.beforeAll(async () => {
  test.setTimeout(180_000);
  writeWideProject(join(env("LP_E2E_TMP"), "inputs"));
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
    data: { username: "cap-eng", display_name: "Carl Cap", password: PASSWORD, admin: false },
  });
  expect(u.status(), await u.text()).toBe(201);
  const p = await admin.ctx.post("/api/v1/projects", { headers: h, data: { name: "Wide line" } });
  expect(p.status()).toBe(201);
  ids.pid = (await p.json()).id;
  const m = await admin.ctx.put(`/api/v1/projects/${ids.pid}/members/cap-eng`, {
    headers: h,
    data: { roles: ["author"] },
  });
  expect(m.status()).toBe(204);
  const eng = await session("cap-eng");
  const started = await eng.ctx.post(`/api/v1/projects/${ids.pid}/analyses`, {
    headers: { "X-CSRF-Token": eng.csrf },
    data: {
      title: "Release interlock edit (wide project)",
      old_path: "wide/old",
      new_path: "wide/new",
      register_path: "press/register.json",
      hints_path: "press/hints.json",
    },
  });
  expect(started.status(), await started.text()).toBe(202);
  let job = (await started.json()) as { id: string; state: string; analysis_id: string | null };
  for (let i = 0; i < 1200 && (job.state === "queued" || job.state === "running"); i += 1) {
    await new Promise((r) => setTimeout(r, 100));
    job = await (await eng.ctx.get(`/api/v1/projects/${ids.pid}/jobs/${job.id}`)).json();
  }
  expect(job.state, JSON.stringify(job)).toBe("done");
  ids.aid = job.analysis_id ?? "";
  const t = await eng.ctx.get(`/api/v1/projects/${ids.pid}/analyses/${ids.aid}/trace/SF-03`);
  expect(t.status(), await t.text()).toBe(200);
  answer = (await t.json()) as TraceAnswer;
});

async function signIn(page: Page): Promise<void> {
  await page.goto(`${env("LP_E2E_BASE_URL")}/#/`);
  await page.getByLabel("Username").fill("cap-eng");
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Dashboard" })).toBeVisible();
}

test("the API answer is cut at the display cap and keeps the evidence", () => {
  const a = answer;
  if (a === undefined) throw new Error("no trace answer");
  const tr = a.truncated;
  if (tr === undefined) throw new Error("the graph was not truncated");
  expect(tr.nodes_total).toBeGreaterThan(WIDE);
  expect(tr.nodes_shown).toBe(tr.node_limit);
  expect(a.function.nodes.length).toBe(tr.nodes_shown);
  // Elements left out are not on a change path; none of them is affected.
  expect(tr.hidden_nodes.affected).toBe(0);
  const evidence = a.function.nodes.filter((n) => n.on_path || n.impact === "affected");
  expect(evidence.length).toBeGreaterThan(0);
});

const TEXT = {
  en: {
    note: (s: number, t: number, es: number, et: number) =>
      `shown are ${s} of ${t} elements and ${es} of ${et} connections`,
    hidden: (a: number, u: number, n: number) =>
      `Elements not shown: ${a} affected, ${u} unknown, ${n} not on a change path.`,
    kept: "Always shown: every element on the change path",
    heading: /Traceability graph: SF-03/,
    affected: "Affected",
  },
  de: {
    note: (s: number, t: number, es: number, et: number) =>
      `Angezeigt werden ${s} von ${t} Elementen und ${es} von ${et} Verbindungen`,
    hidden: (a: number, u: number, n: number) =>
      `Nicht angezeigte Elemente: ${a} betroffen, ${u} unbekannt, ${n} nicht auf einem Änderungspfad.`,
    kept: "Immer angezeigt: jedes Element auf dem Änderungspfad",
    heading: /Rückverfolgungsgraph: SF-03/,
    affected: "Betroffen",
  },
} as const;

for (const locale of ["en", "de"] as const) {
  test(`the page says the graph is cut and shows the evidence (${locale})`, async ({ page }) => {
    const a = answer;
    const tr = a?.truncated;
    if (a === undefined || tr === undefined) throw new Error("no truncated trace answer");
    const T = TEXT[locale];
    await signIn(page);
    if (locale === "de") await page.getByRole("button", { name: "DE", exact: true }).click();
    await page.goto(
      `${env("LP_E2E_BASE_URL")}/#/projects/${ids.pid}/analyses/${ids.aid}/trace/SF-03`,
    );
    await expect(page.getByRole("heading", { level: 2, name: T.heading })).toBeVisible();
    const note = page.getByTestId("trace-truncated");
    await expect(note).toBeVisible();
    // Totals below 1,000: no digit grouping in either language.
    expect(tr.nodes_total).toBeLessThan(1000);
    await expect(note).toContainText(
      T.note(tr.nodes_shown, tr.nodes_total, tr.edges_shown, tr.edges_total),
    );
    const h = tr.hidden_nodes;
    await expect(note).toContainText(T.hidden(h.affected, h.unknown, h.none));
    await expect(note).toContainText(T.kept);

    // The graph shows exactly the elements of the answer, the evidence among them.
    const svg = page.getByTestId("trace-svg");
    await expect(svg).toBeVisible();
    const shown = await svg
      .locator("[data-node-id]")
      .evaluateAll((els) => els.map((e) => e.getAttribute("data-node-id")).sort());
    expect(shown).toEqual(a.function.nodes.map((n) => n.id).sort());
    for (const n of a.function.nodes.filter((x) => x.on_path || x.impact === "affected")) {
      expect(shown).toContain(n.id);
    }
    const main = svg.locator('[data-node-id^="unit:"][aria-label^="SafetyMain"]');
    await expect(main).toHaveAttribute("aria-label", new RegExp(T.affected));

    const r = await new AxeBuilder({ page }).withTags(WCAG).analyze();
    const v = r.violations.map(
      (x) => `${x.id}: ${x.nodes.map((n) => n.target.join(" ")).join(", ")}`,
    );
    expect(v, `${locale}: axe violations`).toEqual([]);
  });
}
