#!/usr/bin/env node
// Checks dist-demo/ the way it will be hosted: served by relative path under a strict CSP,
// inside a sandboxed iframe, with no backend. Drives the main journey with Playwright and
// fails on console errors, CSP violations, failed requests or requests to other hosts.
//
// Usage: node test-demo.cjs [dist-demo folder] [screenshot folder]
// Needs Playwright with Chromium (`playwright` on NODE_PATH, or tests/e2e dependencies).
"use strict";
const http = require("node:http");
const fs = require("node:fs");
const path = require("node:path");
const { createRequire } = require("node:module");

const here = __dirname;
const dist = path.resolve(process.argv[2] ?? path.join(here, "dist-demo"));
const shots = process.argv[3] ? path.resolve(process.argv[3]) : null;

function loadPlaywright() {
  try {
    return require("playwright");
  } catch {
    return createRequire(path.join(here, "../../tests/e2e/package.json"))("@playwright/test");
  }
}
const { chromium } = loadPlaywright();

// The hosting CSP of the artifact page (stricter parts of the app's own meta CSP also apply).
const CSP =
  "default-src 'self'; script-src 'self' 'unsafe-inline'; " +
  "style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; " +
  "font-src https://fonts.gstatic.com data:; img-src data: blob: 'self'; connect-src 'self'";
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".json": "application/json",
  ".txt": "text/plain; charset=utf-8",
};
// The text a replayed comment shows (tools/static-demo/capture.py DEMO_COMMENT).
const DEMO_COMMENT = "Evidence path checked against the change during the review. (SYNTHETIC)";
const PARENT = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>host</title>
<style>html,body{margin:0}iframe{border:0;width:100%;height:1000px;display:block}</style></head>
<body><iframe id="demo" src="/a/demo/index.html" title="demo"
sandbox="allow-scripts allow-same-origin allow-forms"></iframe></body></html>`;

function serve() {
  const server = http.createServer((req, res) => {
    const url = new URL(req.url, "http://127.0.0.1");
    if (url.pathname === "/" || url.pathname === "/index.html") {
      res.writeHead(200, { "Content-Type": TYPES[".html"] });
      res.end(PARENT);
      return;
    }
    const prefix = "/a/demo/";
    const rel = url.pathname.startsWith(prefix) ? url.pathname.slice(prefix.length) : null;
    const file = rel === null ? null : path.join(dist, path.normalize(rel));
    if (file === null || !file.startsWith(dist) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
      res.writeHead(404, { "Content-Type": "text/plain" });
      res.end("not found");
      return;
    }
    res.writeHead(200, {
      "Content-Type": TYPES[path.extname(file)] ?? "application/octet-stream",
      "Content-Security-Policy": CSP,
      "X-Content-Type-Options": "nosniff",
    });
    fs.createReadStream(file).pipe(res);
  });
  return new Promise((ok) => server.listen(0, "127.0.0.1", () => ok(server)));
}

function check(cond, msg) {
  if (!cond) throw new Error(msg);
}

async function main() {
  check(fs.existsSync(path.join(dist, "index.html")), `no index.html in ${dist}`);
  if (shots !== null) fs.mkdirSync(shots, { recursive: true });
  const server = await serve();
  const base = `http://127.0.0.1:${server.address().port}`;
  const browser = await chromium.launch();
  const problems = [];
  try {
    const context = await browser.newContext({
      viewport: { width: 1440, height: 1000 },
      deviceScaleFactor: 2,
      locale: "en-GB",
      colorScheme: "light",
      reducedMotion: "reduce",
    });
    await context.addInitScript(() => {
      document.addEventListener("securitypolicyviolation", (e) => {
        console.error(`CSP violation: ${e.violatedDirective} ${e.blockedURI}`);
      });
    });
    const page = await context.newPage();
    page.on("console", (m) => {
      // Chromium warns about the host's own sandbox flags (allow-scripts + allow-same-origin);
      // that is the hosting page's choice, not something the demo does.
      if (m.text().includes("can escape its sandboxing")) return;
      if (m.type() === "error" || m.type() === "warning") problems.push(`console ${m.type()}: ${m.text()}`);
    });
    page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
    page.on("requestfailed", (r) => problems.push(`request failed: ${r.url()} ${r.failure()?.errorText}`));
    page.on("request", (r) => {
      if (!r.url().startsWith(base)) problems.push(`request to another host: ${r.url()}`);
    });
    page.on("response", (r) => {
      if (r.status() >= 400) problems.push(`HTTP ${r.status()}: ${r.url()}`);
    });
    page.on("dialog", (d) => {
      problems.push(`dialog: ${d.type()} ${d.message()}`);
      void d.dismiss();
    });
    page.on("download", () => problems.push("a download started"));

    await page.goto(base);
    const f = page.frameLocator("#demo");
    const frame = () => page.frame({ url: /\/a\/demo\// });

    // The app's message for an API the demo does not answer (EN, DE). No page may show it.
    const NOT_AVAILABLE = [
      "This function is not available on the server.",
      "Diese Funktion ist auf dem Server nicht verfügbar.",
    ];
    const available = async (where) => {
      const body = await frame().evaluate(() => document.body.innerText);
      for (const m of NOT_AVAILABLE) check(!body.includes(m), `${where}: page says "${m}"`);
    };

    const shot = async (name) => {
      await available(name);
      if (shots === null) return;
      const h = await frame().evaluate(() => document.documentElement.scrollHeight);
      await page.evaluate((x) => {
        document.getElementById("demo").style.height = `${x}px`;
      }, Math.max(1000, h + 40));
      await frame().evaluate(() => window.scrollTo(0, 0));
      await page.screenshot({ path: path.join(shots, `${name}.png`), fullPage: true });
      await page.evaluate(() => {
        document.getElementById("demo").style.height = "1000px";
      });
      console.log(`shot ${name}`);
    };

    const go = (hash) => frame().evaluate((h) => {
      window.location.hash = h;
    }, hash);
    const main = () => f.getByRole("navigation", { name: "Main" });

    // The file viewer (a captured download in a sandboxed frame): its text, then close it.
    const viewer = async (name, contains, shotName) => {
      const dialog = f.getByRole("dialog", { name });
      await dialog.waitFor();
      await dialog.getByText(/^SHA-256 (of the file|der Datei): [0-9a-f]{64}$/).waitFor();
      const file = await dialog.locator("iframe").getAttribute("src");
      check(/^\.\/files\/[0-9a-f]{24}\.(html|json|txt)$/.test(file), `viewer file ${file}`);
      const inner = page.frame({ url: new RegExp(`/files/${file.slice(8).replace(".", "\\.")}$`) });
      check(inner !== null, `viewer frame ${file}`);
      await inner.waitForLoadState();
      if (contains !== null) {
        const t = await inner.evaluate(() => document.body?.innerText ?? "");
        check(t.includes(contains), `viewer ${file}: no "${contains}"`);
      }
      if (shotName) await shot(shotName);
      await dialog.getByRole("button", { name: /^(Close|Schließen)$/ }).click();
      await dialog.waitFor({ state: "hidden" });
    };

    // Start: signed in as the demo reviewer on the analysis list of the press project.
    const banner = f.locator(".lpdemo-bar__text");
    await banner.waitFor();
    check((await banner.textContent()).startsWith("Demo with synthetic data."), "banner EN");
    await f.getByRole("heading", { level: 2, name: /Press line 7/ }).waitFor();
    await shot("01-start-project-analyses");

    // Sign out and in again (any password).
    await f.getByRole("button", { name: "Sign out" }).click();
    await f.getByRole("heading", { level: 2, name: "Sign in" }).waitFor();
    await shot("02-login");
    await f.getByLabel("Username").fill("nobody");
    await f.getByLabel("Password").fill("x");
    await f.getByRole("button", { name: "Sign in" }).click();
    await f.getByText("Username or password is not correct.").waitFor();
    await f.getByLabel("Username").fill("reviewer");
    await f.getByLabel("Password").fill("any password");
    await f.getByRole("button", { name: "Sign in" }).click();
    // The route is kept across sign-out and sign-in.
    await f.getByRole("heading", { level: 2, name: /Press line 7/ }).waitFor();
    await main().getByRole("link", { name: "Dashboard" }).click();
    await f.getByRole("heading", { level: 2, name: "Dashboard" }).waitFor();
    await f.getByRole("table", { name: "Waiting for your decision" }).first().waitFor();
    await shot("03-dashboard-reviewer");

    // Notifications: the author mentioned the reviewer in a comment (captured).
    await f.getByRole("button", { name: "Notifications, 1 unread" }).click();
    await f.getByRole("heading", { name: "Notifications", exact: true }).waitFor();
    // The dashboard lists unread mentions too (ADR-0049): look inside the panel.
    await f
      .getByRole("region", { name: "Notifications" })
      .getByText(/Demo Author mentioned you in a comment on CA-0001/)
      .waitFor();
    await shot("03b-notifications");
    await f.getByRole("button", { name: "Mark all as read" }).click();
    await f.getByRole("button", { name: "Notifications", exact: true }).waitFor();
    await f.getByRole("button", { name: "Notifications", exact: true }).click();

    // Projects -> analysis list -> the affected analysis with its evidence path.
    await main().getByRole("link", { name: "Projects" }).click();
    await f.getByRole("link", { name: /Robot cell GLX/ }).waitFor();
    await shot("04-projects");
    await f.getByRole("link", { name: /Press line 7/ }).click();
    await f.getByRole("heading", { level: 2, name: /Press line 7/ }).waitFor();
    await f.getByRole("link", { name: /Release interlock/ }).click();
    const sf03 = f.getByRole("article", { name: /^SF-03/ });
    await sf03.getByText("Affected", { exact: true }).waitFor();
    await sf03.getByRole("group", { name: "Evidence path for SF-03" }).waitFor();
    await f.getByRole("article", { name: /^SF-01/ }).getByText("Not affected", { exact: true }).waitFor();
    await shot("05-analysis-affected-evidence");

    // Traceability graph of SF-03 from the analysis page.
    await sf03.getByRole("link", { name: "Traceability graph of SF-03" }).click();
    await f.getByRole("heading", { level: 2, name: /^Traceability graph: SF-03/ }).waitFor();
    await shot("05b-trace-ca0001-sf03");
    await f.getByRole("link", { name: "Back to the analysis" }).click();

    // Approve with reason, statement and re-authentication.
    await f.getByRole("button", { name: "Approve impact analysis" }).click();
    await f.getByRole("alert").getByText("Confirm the approval statement.").waitFor();
    await f.getByRole("textbox", { name: /^Reason/ }).first().fill(
      "Evidence path for SF-03 checked; re-test VT-03 is planned.",
    );
    await f.getByRole("checkbox").check();
    await f.getByLabel(/^Your password/).fill("any password");
    await f.getByRole("button", { name: "Approve impact analysis" }).click();
    // ADR-0049: the consequence is confirmed in a dialog first.
    await f.getByRole("dialog").getByRole("button", { name: "Approve and sign" }).click();
    await f.getByRole("heading", { name: "Signed change record" }).waitFor();
    await f.getByText("Demo Reviewer (Safety approver)", { exact: true }).waitFor();
    await f.getByText(/Simulated approval/).waitFor();
    await shot("06-analysis-approved");
    // The record download opens the captured, signed record in the viewer.
    await f.getByRole("link", { name: "Download change record" }).click();
    await viewer(/record/, "payloadType", "06b-viewer-signed-record");

    // Rendered changes and the report (the captured HTML report in the viewer).
    await f.getByRole("link", { name: "Show rendered changes" }).click();
    await f.getByRole("heading", { level: 2, name: "Rendered changes" }).waitFor();
    await f.getByRole("figure").first().waitFor();
    await shot("06c-rendered-changes");
    await f.getByRole("link", { name: "HTML (English)" }).click();
    await viewer(/CA-0001\.report\.en\.html/, "Change impact record", "06d-viewer-report-html");
    await f.getByRole("link", { name: "SARIF" }).click();
    await viewer(/CA-0001\.report\.en\.sarif/, "\"runs\"", null);

    // The approval shows in the lists.
    await f.getByRole("navigation", { name: "Breadcrumb" }).getByRole("link", { name: /Press line 7/ }).click();
    await f.getByRole("heading", { level: 2, name: /Press line 7/ }).waitFor();
    const row = f.getByRole("row", { name: /Release interlock/ });
    await row.getByText("Approved", { exact: true }).waitFor();

    // Releases of the press line: the captured release 7.2, its serial numbers, and the
    // change just approved waiting for its test results.
    await f.getByRole("link", { name: "Releases and serial numbers" }).click();
    await f.getByRole("heading", { level: 2, name: "Releases" }).waitFor();
    const releases = f.getByRole("table", { name: "Releases of this project" });
    await releases.getByText("7.2").waitFor();
    const candidates = f.getByRole("table", { name: "Approved changes and their recorded tests" });
    await candidates.getByRole("row", { name: /CA-0001/ }).getByText("Not recorded").waitFor();
    await shot("07-releases-p0001");
    await releases.getByRole("link", { name: /^Download pack lp-pack-/ }).click();
    await f.getByText(/checked offline with logicproof verify-pack: all \d+ checks passed\./).waitFor();
    await shot("07b-release-pack-note");
    // Recording test results is not simulated (no evidence is faked).
    const refs = f.getByRole("textbox", { name: /^Where the result is documented/ });
    for (let i = 0; i < (await refs.count()); i += 1) await refs.nth(i).fill(`Report TR-${i + 1}`);
    await f.getByRole("checkbox", { name: /acceptance steps/ }).check();
    await f.getByRole("button", { name: "Save test results" }).click();
    await f.getByText(/This action is not simulated in the demo/).waitFor();
    await f.getByRole("table", { name: "Serial numbers and the release in force" })
      .getByRole("link", { name: "P7-0102" }).click();
    await f.getByRole("heading", { level: 2, name: "Serial number P7-0102" }).waitFor();
    await f.getByRole("table", { name: "Release history of this serial number" })
      .getByText("In force").waitFor();
    await shot("08-serial-timeline");

    // A comment on a finding (replayed from the capture, with its prepared text).
    await go("#/projects/P-0002/analyses/CA-0004");
    const comment = f.getByRole("textbox", { name: "Comment on SF-03" }).first();
    await comment.fill("Checked the divisor change against the re-test plan.");
    await f.locator("form", { has: comment }).getByRole("button", { name: "Add comment" }).click();
    await f.getByText("Comment added.").waitFor();
    await f.getByText(/^Simulated comment/).waitFor();
    await f.getByText(DEMO_COMMENT).first().waitFor();
    await shot("09-comment-replayed");

    // A disposition change (replayed); afterwards the four-eyes rule blocks the approval.
    await go("#/projects/P-0002/analyses/CA-0005");
    const disp = f.getByRole("group", { name: "Disposition for SF-03" }).first();
    await disp.waitFor();
    const form = f.locator("form", { has: disp });
    await disp.locator('input[value="not-relevant"]').check();
    await form.getByRole("textbox").first().fill(
      "The unscheduled program never runs on this controller; checked in the task list.",
    );
    await form.getByRole("button", { name: "Record disposition" }).click();
    await f.getByText("Disposition recorded for SF-03.").waitFor();
    await f.getByText(/^Simulated: the disposition shown/).waitFor();
    await shot("10-disposition-replayed");

    // Every traceability graph and every rendered-changes page of every analysis loads.
    const traces = await frame().evaluate(() => {
      const D = window.__LP_DEMO__;
      return D.analyses.flatMap((a) =>
        Object.keys(D.views.reviewer[`${a.pid}/${a.aid}`][a.variant])
          .filter((s) => s.startsWith("/trace/"))
          .map((s) => ({ pid: a.pid, aid: a.aid, sf: s.slice(7) })),
      );
    });
    check(traces.length >= 12, `only ${traces.length} traces captured`);
    for (const t of traces) {
      await go(`#/projects/${t.pid}/analyses/${t.aid}/trace/${t.sf}`);
      await f.getByRole("heading", { level: 2, name: new RegExp(`^Traceability graph: ${t.sf}`) }).waitFor();
      await available(`trace ${t.aid} ${t.sf}`);
    }
    for (const aid of new Set(traces.map((t) => `${t.pid}/${t.aid}`))) {
      const [pid, a] = aid.split("/");
      await go(`#/projects/${pid}/analyses/${a}/changes`);
      await f.getByRole("heading", { level: 2, name: "Rendered changes" }).waitFor();
      await f.getByRole("heading", { level: 3, name: "Changes" }).waitFor();
      await available(`changes ${aid}`);
    }
    await go("#/projects/P-0002/analyses/CA-0005/trace/SF-03");
    await f.getByRole("heading", { level: 2, name: /^Traceability graph: SF-03/ }).waitFor();
    await shot("11-trace-ca0005-sf03-unknown");

    // The unknown verdict (L5X project).
    await main().getByRole("link", { name: "Projects" }).click();
    await f.getByRole("link", { name: /Robot cell GLX/ }).click();
    await f.getByRole("link", { name: /Unscheduled OldProg/ }).click();
    await f.getByRole("article", { name: /^SF-03/ }).getByText("Unknown", { exact: true }).waitFor();
    await shot("12-analysis-unknown-l5x");

    // German, then the dark theme: analysis, trace, rendered changes, releases, report.
    await f.getByRole("button", { name: "DE", exact: true }).click();
    await f.getByText(/^Demo mit synthetischen Daten\./).waitFor();
    await f.getByRole("button", { name: "Dunkel", exact: true }).click();
    check((await frame().evaluate(() => document.documentElement.dataset.theme)) === "dark", "dark theme");
    await shot("13-unknown-de-dark");
    await go("#/projects/P-0001/analyses/CA-0001");
    await f.getByRole("heading", { name: "Signierter Änderungsnachweis" }).waitFor();
    await shot("14-approved-de-dark");
    await go("#/projects/P-0001/analyses/CA-0001/trace/SF-03");
    await f.getByRole("heading", { level: 2, name: /^Rückverfolgungsgraph: SF-03/ }).waitFor();
    await shot("15-trace-de-dark");
    await go("#/projects/P-0002/analyses/CA-0004/changes");
    await f.getByRole("heading", { level: 2, name: "Gerenderte Änderungen" }).waitFor();
    await f.getByRole("figure").first().waitFor();
    await shot("16-changes-de-dark");
    await f.getByRole("link", { name: "HTML (Deutsch)" }).click();
    await viewer(/CA-0004\.report\.de\.html/, null, "17-viewer-report-de-dark");
    await go("#/projects/P-0002/releases");
    await f.getByRole("heading", { level: 2, name: "Releases" }).waitFor();
    await f.getByRole("table", { name: /Releases dieses Projekts|Releases of this project/ }).getByText("1.4").waitFor();
    await shot("18-releases-p0002-de-dark");
    await go("#/projects/P-0002/serials/GLX-0008");
    await f.getByRole("heading", { level: 2, name: "Seriennummer GLX-0008" }).waitFor();
    await shot("19-serial-de-dark");

    // The author sends the draft to review; the four-eyes rule blocks the author's approval.
    await f.getByRole("button", { name: "EN", exact: true }).click();
    await f.getByRole("button", { name: "Light", exact: true }).click();
    await f.getByRole("button", { name: "Sign out" }).click();
    await f.getByLabel("Username").fill("author");
    await f.getByLabel("Password").fill("whatever");
    await f.getByRole("button", { name: "Sign in" }).click();
    await f.getByRole("heading", { level: 2, name: /Serial number GLX-0008/ }).waitFor();
    await go("#/projects/P-0002/analyses/CA-0006");
    await f.getByRole("button", { name: "Send to review" }).click();
    await f.getByText("Sent to review.").waitFor();
    await f.getByText(/Four-eyes rule: you authored this analysis/).waitFor();
    await shot("20-author-sent-to-review");

    // The release manager: the release forms; assigning serial numbers is not simulated.
    await f.getByRole("button", { name: "Sign out" }).click();
    await f.getByLabel("Username").fill("release");
    await f.getByLabel("Password").fill("whatever");
    await f.getByRole("button", { name: "Sign in" }).click();
    await go("#/projects/P-0002/releases");
    await f.getByRole("heading", { level: 2, name: "Releases" }).waitFor();
    await f.getByLabel("Serial numbers (required)").fill("GLX-0009");
    await f.getByLabel(/Upload or commissioning date/).fill("2026-12-17");
    await f.getByRole("button", { name: "Assign" }).click();
    await f.getByText(/This action is not simulated in the demo/).waitFor();
    await shot("21-releases-release-manager");

    // The admin sees the user list and opens the audit log export in the viewer.
    await f.getByRole("button", { name: "Sign out" }).click();
    await f.getByLabel("Username").fill("admin");
    await f.getByLabel("Password").fill("whatever");
    await f.getByRole("button", { name: "Sign in" }).click();
    await main().getByRole("link", { name: "Users" }).click();
    await f.getByRole("cell", { name: "Demo Reviewer", exact: true }).waitFor();
    await shot("22-admin-users");
    await f.getByRole("link", { name: "Download the whole audit log" }).click();
    await viewer(/logicproof-audit-all\.jsonl/, '"action":"approval"', "23-viewer-audit-export");

    const misses = await frame().evaluate(() => window.__LP_DEMO_MISSES__);
    check(misses.length === 0, `API calls the demo does not answer: ${misses.join(", ")}`);
  } finally {
    await browser.close();
    server.close();
  }
  if (problems.length > 0) {
    console.error(`static demo: ${problems.length} problem(s):\n  ${problems.join("\n  ")}`);
    process.exit(1);
  }
  console.log("static demo: journey passed; no console errors, CSP violations or blocked requests");
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
