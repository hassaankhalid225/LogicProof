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
};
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

    async function shot(name) {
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
    }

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
    await f.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Dashboard" }).click();
    await f.getByRole("heading", { level: 2, name: "Dashboard" }).waitFor();
    await f.getByRole("table", { name: "Waiting for your decision" }).first().waitFor();
    await shot("03-dashboard-reviewer");

    // Projects -> analysis list -> the affected analysis with its evidence path.
    await f.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Projects" }).click();
    await f.getByRole("link", { name: /Robot cell GLX/ }).waitFor();
    await shot("04-projects");
    await f.getByRole("link", { name: /Press line 7/ }).click();
    await f.getByRole("heading", { level: 2, name: /Press line 7/ }).waitFor();
    await f.getByRole("link", { name: /Release interlock/ }).click();
    const sf03 = f.getByRole("article", { name: /^SF-03/ });
    await sf03.getByText("Affected", { exact: true }).waitFor();
    await sf03.getByRole("navigation", { name: "Evidence path for SF-03" }).waitFor();
    await f.getByRole("article", { name: /^SF-01/ }).getByText("Not affected", { exact: true }).waitFor();
    await shot("05-analysis-affected-evidence");

    // Approve with reason, statement and re-authentication.
    await f.getByRole("button", { name: "Approve impact analysis" }).click();
    await f.getByRole("alert").getByText("Confirm the approval statement.").waitFor();
    await f.getByRole("textbox", { name: /^Reason/ }).first().fill(
      "Evidence path for SF-03 checked; re-test VT-03 is planned.",
    );
    await f.getByRole("checkbox").check();
    await f.getByLabel(/^Your password/).fill("any password");
    await f.getByRole("button", { name: "Approve impact analysis" }).click();
    await f.getByRole("heading", { name: "Signed change record" }).waitFor();
    await f.getByText("Demo Reviewer (Safety approver)", { exact: true }).waitFor();
    await f.getByText(/Simulated approval/).waitFor();
    await f.getByRole("link", { name: "Download change record" }).click();
    await f.getByText("Downloads are disabled in the demo.").waitFor();
    await shot("06-analysis-approved");

    // The approval shows in the lists.
    await f.getByRole("navigation", { name: "Breadcrumb" }).getByRole("link", { name: /Press line 7/ }).click();
    await f.getByRole("heading", { level: 2, name: /Press line 7/ }).waitFor();
    const row = f.getByRole("row", { name: /Release interlock/ });
    await row.getByText("Approved", { exact: true }).waitFor();

    // The unknown verdict (L5X project).
    await f.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Projects" }).click();
    await f.getByRole("link", { name: /Robot cell GLX/ }).click();
    await f.getByRole("link", { name: /Unscheduled OldProg/ }).click();
    await f.getByRole("article", { name: /^SF-03/ }).getByText("Unknown", { exact: true }).waitFor();
    await shot("07-analysis-unknown-l5x");

    // German, then the dark theme.
    await f.getByRole("button", { name: "DE", exact: true }).click();
    await f.getByText(/^Demo mit synthetischen Daten\./).waitFor();
    await f.getByRole("button", { name: "Dunkel", exact: true }).click();
    check((await frame().evaluate(() => document.documentElement.dataset.theme)) === "dark", "dark theme");
    await shot("08-unknown-de-dark");
    await frame().evaluate(() => {
      window.location.hash = "#/projects/P-0001/analyses/CA-0001";
    });
    await f.getByRole("heading", { name: "Signierter Änderungsnachweis" }).waitFor();
    await shot("09-approved-de-dark");

    // The author sends the draft to review; the four-eyes rule blocks the author's approval.
    await f.getByRole("button", { name: "EN", exact: true }).click();
    await f.getByRole("button", { name: "Light", exact: true }).click();
    await f.getByRole("button", { name: "Sign out" }).click();
    await f.getByLabel("Username").fill("author");
    await f.getByLabel("Password").fill("whatever");
    await f.getByRole("button", { name: "Sign in" }).click();
    await f.getByRole("heading", { level: 2, name: /Signierter|Signed change record|CA-0001/ }).first().waitFor();
    await frame().evaluate(() => {
      window.location.hash = "#/projects/P-0002/analyses/CA-0006";
    });
    await f.getByRole("button", { name: "Send to review" }).click();
    await f.getByText("Sent to review.").waitFor();
    await f.getByText(/Four-eyes rule: you authored this analysis/).waitFor();
    await shot("10-author-sent-to-review");

    // The admin sees the user list; adding a user is not simulated.
    await f.getByRole("button", { name: "Sign out" }).click();
    await f.getByLabel("Username").fill("admin");
    await f.getByLabel("Password").fill("whatever");
    await f.getByRole("button", { name: "Sign in" }).click();
    await f.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Users" }).click();
    await f.getByRole("cell", { name: "Demo Reviewer", exact: true }).waitFor();
    await shot("11-admin-users");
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
