// Single sign-on journey (ADR-0041) against the test-only mock OpenID Connect provider
// (lp-oidc-mock on 127.0.0.1 with a throwaway CA and keys). This spec starts its own lp-server
// with an `sso` section, so the other journeys keep a server without single sign-on.
//
// 1. A person signs in at the provider without an account: the sign-in page says an
//    administrator must approve it.
// 2. The administrator creates the account from the request on the Users page.
// 3. The person signs in with the provider and approves an analysis: the approval form asks for
//    a fresh sign-in at the provider (new tab, prompt=login) instead of a password; the signed
//    approval names `oidc`.
// 4. Signing out continues to the provider's logout page.
// 5. A password account links the provider from Account (ADR-0056 §2): a link start without
//    the password is refused; with the password the link is made and listed; the holder
//    removes it; a password change removes it too.
// 6. Over the sign-in rate limit, the "Sign in with …" link shows the server's page (ADR-0062)
//    in English or German, not JSON; a script's fetch() keeps the JSON.
// Every LogicProof screen on the way is checked with axe-core (WCAG 2.0/2.1/2.2 A and AA).
import { type ChildProcess, spawn } from "node:child_process";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, request as playwrightRequest, test } from "@playwright/test";
import { freePort, PASSWORD, ROOT, run, waitForHealth } from "./global-setup";

/** A confirmation dialog (ADR-0049) is open with focus on Cancel; choose its confirm button. */
async function confirmDialog(page: Page, name: string): Promise<void> {
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Cancel", exact: true })).toBeFocused();
  await dialog.getByRole("button", { name, exact: true }).click();
  await expect(dialog).toHaveCount(0);
}

/** Optional screenshots for people (`LP_E2E_SHOTS=<dir> just e2e`). */
async function shot(page: Page, name: string): Promise<void> {
  const dir = process.env.LP_E2E_SHOTS;
  if (dir === undefined) return;
  mkdirSync(dir, { recursive: true });
  await page.screenshot({ path: join(dir, `${name}.png`), fullPage: true });
}

test.describe.configure({ mode: "serial" });
// The mock provider's certificate comes from a throwaway CA that the browser does not know.
// lp-server itself trusts only that CA (`ca_file`), with normal certificate checks.
test.use({ ignoreHTTPSErrors: true });

const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const SECRET = "e2e mock client secret";

const env = (name: string): string => {
  const v = process.env[name];
  if (v === undefined) throw new Error(`${name} not set (global setup did not run)`);
  return v;
};

const st: {
  tmp: string;
  base: string;
  issuer: string;
  pid: string;
  aid: string;
  children: ChildProcess[];
} = { tmp: "", base: "", issuer: "", pid: "", aid: "", children: [] };

async function expectAccessible(page: Page, label: string): Promise<void> {
  const r = await new AxeBuilder({ page }).withTags(WCAG).analyze();
  const found = r.violations.map(
    (v) =>
      `${label}: ${v.id} (${v.impact}) ${v.help}\n  ${v.nodes.map((n) => n.target.join(" ")).join("\n  ")}`,
  );
  expect(found, found.join("\n")).toEqual([]);
}

async function waitForFile(path: string): Promise<string> {
  for (let i = 0; i < 300; i += 1) {
    if (existsSync(path)) {
      const text = readFileSync(path, "utf8");
      if (text !== "") return text;
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`${path} did not appear within 30 s`);
}

type Api = { ctx: Awaited<ReturnType<typeof playwrightRequest.newContext>>; csrf: string };

async function apiLogin(username: string): Promise<Api> {
  const ctx = await playwrightRequest.newContext({ baseURL: st.base });
  const r = await ctx.post("/api/v1/session", { data: { username, password: PASSWORD } });
  expect(r.status(), await r.text()).toBe(200);
  return { ctx, csrf: (await r.json()).csrf_token };
}

async function call(s: Api, method: "POST" | "PUT", path: string, data: unknown) {
  const r = await s.ctx.fetch(`/api/v1${path}`, {
    method,
    data,
    headers: { "X-CSRF-Token": s.csrf },
  });
  const text = await r.text();
  return { status: r.status(), body: text === "" ? null : JSON.parse(text) };
}

/** At the mock provider's sign-in form: sign `subject` in. */
async function providerSignIn(page: Page, subject: string): Promise<void> {
  await expect(
    page.getByRole("heading", { name: "Mock identity provider (test only)" }),
  ).toBeVisible();
  await page.getByLabel("Subject").fill(subject);
  await page.getByRole("button", { name: "Sign in at the mock IdP" }).click();
}

test.beforeAll(async () => {
  st.tmp = mkdtempSync(join(tmpdir(), "lp-e2e-sso-"));
  const port = await freePort();
  st.base = `http://127.0.0.1:${port}`;
  const redirect = `${st.base}/api/v1/sso/callback`;
  const info = join(st.tmp, "idp.json");
  const ca = join(st.tmp, "idp-ca.pem");
  const idpLog = openSync(join(st.tmp, "idp.log"), "a");
  const idp = spawn(
    env("LP_E2E_OIDC_MOCK"),
    ["--redirect-uri", redirect, "--client-secret", SECRET, "--ca-out", ca, "--info-out", info],
    { stdio: ["ignore", idpLog, idpLog] },
  );
  st.children.push(idp);
  st.issuer = JSON.parse(await waitForFile(info)).issuer;
  await waitForFile(ca);
  const secretFile = join(st.tmp, "client-secret");
  writeFileSync(secretFile, `${SECRET}\n`, { mode: 0o600 });
  chmodSync(secretFile, 0o600);

  const config = join(st.tmp, "server.json");
  writeFileSync(
    config,
    JSON.stringify({
      bind: `127.0.0.1:${port}`,
      data_dir: join(st.tmp, "data"),
      input_root: join(env("LP_E2E_TMP"), "inputs"),
      input_root_label: "the E2E input folder",
      signing_key: join(env("LP_E2E_TMP"), "keys/server.key"),
      web_dist: join(ROOT, "apps/web/dist"),
      sso: {
        display_name: "Mock IdP",
        issuer: st.issuer,
        client_id: "logicproof",
        client_secret_file: secretFile,
        redirect_uri: redirect,
        ca_file: ca,
      },
    }),
  );
  const server = env("LP_E2E_SERVER");
  for (const [u, name, admin] of [
    ["admin", "Ada Admin", true],
    ["eng", "Erik Engineer", false],
  ] as const) {
    run(
      server,
      [
        "user-add",
        "--config",
        config,
        "--username",
        u,
        "--display-name",
        name,
        ...(admin ? ["--admin"] : []),
      ],
      `${PASSWORD}\n`,
    );
  }
  const log = openSync(join(st.tmp, "server.log"), "a");
  const child = spawn(server, ["serve", "--config", config], { stdio: ["ignore", log, log] });
  st.children.push(child);
  await waitForHealth(st.base);

  // The project and an analysis in review, through the API.
  const admin = await apiLogin("admin");
  const p = await call(admin, "POST", "/projects", { name: "SSO line" });
  expect(p.status).toBe(201);
  st.pid = p.body.id;
  expect(
    (await call(admin, "PUT", `/projects/${st.pid}/members/eng`, { roles: ["author"] })).status,
  ).toBe(204);
  const eng = await apiLogin("eng");
  const started = await call(eng, "POST", `/projects/${st.pid}/analyses`, {
    title: "Release interlock (SSO approval)",
    old_path: "press/old",
    new_path: "press/new",
    register_path: "press/register.json",
    hints_path: "press/hints.json",
  });
  expect(started.status, JSON.stringify(started.body)).toBe(202);
  let job = started.body as { id: string; state: string; analysis_id: string | null };
  for (let i = 0; i < 600 && (job.state === "queued" || job.state === "running"); i += 1) {
    await new Promise((r) => setTimeout(r, 100));
    job = await (await eng.ctx.get(`/api/v1/projects/${st.pid}/jobs/${job.id}`)).json();
  }
  expect(job.state, JSON.stringify(job)).toBe("done");
  st.aid = job.analysis_id ?? "";
  const detail = await (await eng.ctx.get(`/api/v1/projects/${st.pid}/analyses/${st.aid}`)).json();
  for (const f of detail.findings as {
    id: string;
    allowed: string[];
    justification_required: string[];
  }[]) {
    const kind = f.allowed.includes("confirmed") ? "confirmed" : "not-relevant";
    const r = await call(
      eng,
      "PUT",
      `/projects/${st.pid}/analyses/${st.aid}/findings/${f.id}/disposition`,
      f.justification_required.includes(kind)
        ? { kind, justification: "Checked against the evidence path during the review." }
        : { kind },
    );
    expect(r.status, JSON.stringify(r.body)).toBe(200);
  }
  const submit = await call(eng, "POST", `/projects/${st.pid}/analyses/${st.aid}/decisions`, {
    action: "submit",
  });
  expect(submit.status, JSON.stringify(submit.body)).toBe(200);
});

test.afterAll(async () => {
  for (const c of st.children.reverse()) {
    c.kill("SIGTERM");
    if (c.exitCode === null) await new Promise((r) => c.once("exit", r));
  }
  if (process.env.LP_E2E_KEEP === undefined) rmSync(st.tmp, { recursive: true, force: true });
});

test("an unknown identity waits for an administrator", async ({ page }) => {
  await page.goto(st.base);
  const sso = page.getByRole("link", { name: "Sign in with Mock IdP" });
  await expect(sso).toBeVisible();
  // Local accounts stay available next to single sign-on (ADR-0011 option A).
  await expect(page.getByLabel("Password")).toBeVisible();
  await expectAccessible(page, "sign-in with SSO");
  await shot(page, "sso-01-login");
  await sso.click();
  await providerSignIn(page, "rosa-idp");
  await expect(
    page.getByText(/An administrator must create or approve your account/),
  ).toBeVisible();
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();
  // The address no longer carries the result.
  expect(new URL(page.url()).search).toBe("");
  await expectAccessible(page, "sign-in with a pending request");
});

test("the administrator creates the account from the request", async ({ page }) => {
  await page.goto(st.base);
  await page.getByLabel("Username").fill("admin");
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.goto(`${st.base}/#/admin/users`);
  await expect(page.getByRole("heading", { name: "Single sign-on requests" })).toBeVisible();
  await expect(page.getByText("rosa-idp", { exact: true })).toBeVisible();
  await expectAccessible(page, "users page with an SSO request");
  const username = page.getByLabel(/^Username for the new account/);
  await expect(username).toHaveValue("rosa-idp");
  await username.fill("rosa");
  await page.getByLabel(/^Display name for the new account/).fill("Rosa Reviewer");
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByText(/Account rosa created and linked/)).toBeVisible();
  await expect(page.getByText("No open requests.")).toBeVisible();
  // Roles stay in LogicProof: the administrator grants them.
  const admin = await apiLogin("admin");
  const r = await call(admin, "PUT", `/projects/${st.pid}/members/rosa`, {
    roles: ["safety-approver"],
  });
  expect(r.status).toBe(204);
});

test("the person signs in with the provider and approves after a fresh sign-in", async ({
  page,
  context,
}) => {
  await page.goto(st.base);
  await page.getByRole("link", { name: "Sign in with Mock IdP" }).click();
  await providerSignIn(page, "rosa-idp");
  await expect(page.getByText("Rosa Reviewer")).toBeVisible();
  await page.goto(`${st.base}/#/projects/${st.pid}/analyses/${st.aid}`);
  const reauth = page.getByRole("link", { name: /Sign in again at Mock IdP/ });
  await expect(reauth).toBeVisible();
  await expect(page.getByLabel(/^Your password/)).toHaveCount(0);
  await expect(page.getByText(/Not confirmed yet/)).toBeVisible();
  await expectAccessible(page, "approval form of an SSO session");

  await page
    .getByRole("textbox", { name: /^Reason/ })
    .first()
    .fill("Reviewed the path to SF-03 and the suggested re-test VT-03.");
  await page.getByRole("checkbox", { name: /I have reviewed/ }).check();
  // Without the fresh sign-in, the form says what is missing.
  await page.getByRole("button", { name: "Approve impact analysis" }).click();
  await expect(page.getByRole("alert")).toContainText(
    "Sign in again at the identity provider before you approve.",
  );

  const [tab] = await Promise.all([context.waitForEvent("page"), reauth.click()]);
  await tab.waitForLoadState();
  // The provider was asked for a new sign-in (prompt=login, max_age=0).
  await expect(tab.locator("#reauth")).toBeVisible();
  await providerSignIn(tab, "rosa-idp");
  await expect(tab.getByText(/Your identity was confirmed at Mock IdP/)).toBeVisible();
  await expectAccessible(tab, "re-authentication done");
  await tab.close();

  await expect(page.getByText("Confirmed at Mock IdP. Approve within 5 minutes.")).toBeVisible({
    timeout: 15_000,
  });
  // The error of the first attempt does not stay next to the confirmation.
  await expect(page.getByText("The action was not carried out")).toHaveCount(0);
  await shot(page, "sso-02-reauth-confirmed");
  await page.getByRole("button", { name: "Approve impact analysis" }).click();
  await confirmDialog(page, "Approve and sign");
  await expect(page.getByText("Approved. The signed change record was created.")).toBeVisible({
    timeout: 60_000,
  });
  await expect(page.getByText("The action was not carried out")).toHaveCount(0);

  // The signed approval names how the approver re-authenticated.
  const approval = await page.request.get(
    `${st.base}/api/v1/projects/${st.pid}/analyses/${st.aid}/approval`,
  );
  expect(approval.status()).toBe(200);
  const envelope = JSON.parse(await approval.text()) as { payload: string };
  const statement = Buffer.from(envelope.payload, "base64").toString("utf8");
  expect(statement).toContain('"reauthentication":"oidc"');

  // Signing out also signs out at the provider (RP-initiated logout).
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(
    page.getByRole("heading", { name: "Signed out at the mock identity provider" }),
  ).toBeVisible();
  expect(page.url().startsWith(`${st.issuer}/logout?client_id=logicproof&id_token_hint=`)).toBe(
    true,
  );
});

test("a password account links with its password, sees the link and loses it with a password change", async ({
  page,
}) => {
  await page.goto(st.base);
  await page.getByLabel("Username").fill("eng");
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Dashboard" })).toBeVisible();

  // Starting a link directly (a crafted or old link) without the password: refused.
  await page.goto(`${st.base}/api/v1/sso/login?purpose=link`);
  await expect(page.getByRole("alert").first()).toContainText("Linking needs your password first");
  await expect(page.getByRole("heading", { level: 2, name: "Your account" })).toBeVisible();
  await page.getByRole("button", { name: "Dismiss" }).click();

  await page.getByRole("button", { name: "Link Mock IdP" }).click();
  const password = page.getByLabel("Your password (required)");
  await expect(password).toBeFocused();
  await password.fill("not the password");
  await page.getByRole("button", { name: "Confirm and continue to Mock IdP" }).click();
  await expect(page.getByRole("alert")).toContainText("The password is not correct.");
  await expectAccessible(page, "link proof refused");
  await password.fill(PASSWORD);
  await page.getByRole("button", { name: "Confirm and continue to Mock IdP" }).click();
  await providerSignIn(page, "erik-idp");
  await expect(
    page.getByText("Single sign-on with Mock IdP is now linked to your account."),
  ).toBeVisible();
  const list = page.getByRole("list", { name: "Linked identities" });
  await expect(list).toContainText("erik-idp");
  await expect(list).toContainText(st.issuer);
  await expect(list).toContainText("You, with your password as proof");
  await expect(page.getByText(/Changing your password also removes the link/)).toBeVisible();
  await expectAccessible(page, "account with a linked identity");
  await shot(page, "sso-03-account-linked");

  // The holder removes the link.
  await page.getByRole("button", { name: "Remove link: Mock IdP" }).click();
  await confirmDialog(page, "Remove link");
  await expect(
    page.getByText(/The link to Mock IdP was removed\. Your other sessions/),
  ).toBeVisible();
  await expect(list).toHaveCount(0);

  // Linked again, then the password change removes the link.
  await page.getByRole("button", { name: "Link Mock IdP" }).click();
  await page.getByLabel("Your password (required)").fill(PASSWORD);
  await page.getByRole("button", { name: "Confirm and continue to Mock IdP" }).click();
  await providerSignIn(page, "erik-idp");
  await expect(list).toContainText("erik-idp");
  await page.getByLabel("Current password (required)").fill(PASSWORD);
  await page.getByLabel("New password (required)").fill(`${PASSWORD} changed`);
  await page.getByLabel("Repeat the password (required)").fill(`${PASSWORD} changed`);
  await page.getByRole("button", { name: "Change password" }).click();
  await expect(
    page.getByText(/The link to Mock IdP was removed with the password change/),
  ).toBeVisible();
  await expect(list).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Link Mock IdP" })).toBeVisible();
  await expectAccessible(page, "account after the password change");

  // The audit log has both removals with their reason.
  const admin = await apiLogin("admin");
  const audit = await admin.ctx.get("/api/v1/audit/export?action=sso.unlink");
  const text = await audit.text();
  expect(audit.status(), text).toBe(200);
  expect(text).toContain('"self"');
  expect(text).toContain("password-change");
});

// ADR-0062: over the sign-in rate limit (10 at once per address; every request of this spec
// comes from 127.0.0.1), a person who selects "Sign in with …" sees a page, not JSON. Last in
// this serial file: it uses up the allowance.
test("too many sign-in starts show a page with the wait time and a way back", async ({
  page,
  browser,
}) => {
  await page.goto(st.base);
  const sso = page.getByRole("link", { name: "Sign in with Mock IdP" });
  await expect(sso).toBeVisible();
  // Use up the allowance with top-level navigations to the start route.
  let limited = false;
  for (let i = 0; i < 15 && !limited; i += 1) {
    const r = await page.goto(`${st.base}/api/v1/sso/login`);
    limited = r?.status() === 429;
  }
  expect(limited).toBe(true);
  // The real journey: the sign-in page's link.
  await page.goto(st.base);
  const [res] = await Promise.all([
    page.waitForResponse((r) => r.url().includes("/api/v1/sso/login")),
    page.getByRole("link", { name: "Sign in with Mock IdP" }).click(),
  ]);
  expect(res.status()).toBe(429);
  const h = await res.allHeaders();
  expect(h["content-type"]).toBe("text/html; charset=utf-8");
  expect(Number(h["retry-after"])).toBeGreaterThan(0);
  expect(h["content-security-policy"]).toMatch(/^default-src 'none'; style-src 'sha256-/);
  await expect(
    page.getByRole("heading", { level: 1, name: "Too many sign-in attempts" }),
  ).toBeVisible();
  await expect(page.getByText(/^Try again in \d+ seconds?\.$/)).toBeVisible();
  await expectAccessible(page, "429 page (English)");
  await shot(page, "sso-04-rate-limited");
  // Keyboard: the link back is reachable and visibly focused; it leads to the sign-in page.
  const back = page.getByRole("link", { name: "Back to sign-in" });
  await page.keyboard.press("Tab");
  await expect(back).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 2, name: "Sign in" })).toBeVisible();

  // German browser: the page in German.
  const de = await browser.newContext({ locale: "de-DE" });
  const p = await de.newPage();
  const r = await p.goto(`${st.base}/api/v1/sso/login`);
  expect(r?.status()).toBe(429);
  await expect(p.locator("html")).toHaveAttribute("lang", "de");
  await expect(
    p.getByRole("heading", { level: 1, name: "Zu viele Anmeldeversuche" }),
  ).toBeVisible();
  await expect(p.getByRole("link", { name: "Zurück zur Anmeldung" })).toBeVisible();
  await expectAccessible(p, "429 page (German)");
  await de.close();

  // A script on the page keeps the JSON (fetch() is not a navigation).
  const json = await page.evaluate(async () => {
    const x = await fetch("/api/v1/sso/login", { headers: { Accept: "text/html" } });
    return { status: x.status, type: x.headers.get("content-type"), body: await x.text() };
  });
  expect(json.status).toBe(429);
  expect(json.type).toBe("application/problem+json");
  expect(JSON.parse(json.body).code).toBe("sso.rate-limited");
});
