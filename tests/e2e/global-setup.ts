// Starts a real lp-server with the built web app on a free loopback port, with synthetic
// inputs in a fresh temp folder: the press fixture as "old" and a copy with one changed
// operator as "new". No network access beyond 127.0.0.1; keys are generated per run.
import { spawn, spawnSync } from "node:child_process";
import {
  copyFileSync,
  cpSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
export const PASSWORD = "correct horse battery staple";

function run(cmd: string, args: string[], input?: string): string {
  const r = spawnSync(cmd, args, { cwd: ROOT, encoding: "utf8", input, stdio: "pipe" });
  if (r.status !== 0) {
    throw new Error(`${cmd} ${args.join(" ")} failed (${r.status}):\n${r.stdout}\n${r.stderr}`);
  }
  return r.stdout;
}

function freePort(): Promise<number> {
  return new Promise((ok, fail) => {
    const s = createServer();
    s.once("error", fail);
    s.listen(0, "127.0.0.1", () => {
      const addr = s.address();
      const port = typeof addr === "object" && addr !== null ? addr.port : 0;
      s.close(() => ok(port));
    });
  });
}

async function waitForHealth(base: string): Promise<void> {
  for (let i = 0; i < 300; i += 1) {
    try {
      const r = await fetch(`${base}/healthz`);
      if (r.ok) return;
    } catch {
      // not up yet
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error("lp-server did not become healthy within 30 s");
}

/** Signs in through the API and returns the cookie and CSRF token. */
async function signIn(base: string, username: string) {
  const r = await fetch(`${base}/api/v1/session`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ username, password: PASSWORD }),
  });
  if (!r.ok) throw new Error(`login ${username}: ${r.status} ${await r.text()}`);
  const cookie = (r.headers.get("set-cookie") ?? "").split(";")[0] ?? "";
  const body = (await r.json()) as { csrf_token: string };
  return { cookie, csrf: body.csrf_token };
}

async function call(
  base: string,
  auth: { cookie: string; csrf: string },
  method: string,
  path: string,
  body: unknown,
) {
  const r = await fetch(`${base}${path}`, {
    method,
    headers: { "Content-Type": "application/json", Cookie: auth.cookie, "X-CSRF-Token": auth.csrf },
    body: JSON.stringify(body),
  });
  if (!r.ok) throw new Error(`${method} ${path}: ${r.status} ${await r.text()}`);
  const text = await r.text();
  return (text === "" ? {} : JSON.parse(text)) as Record<string, unknown>;
}

export default async function globalSetup(): Promise<() => Promise<void>> {
  if (process.env.LP_E2E_SKIP_BUILD === undefined) {
    run("pnpm", ["--filter", "@logicproof/web", "build"]);
    run("cargo", ["build", "--locked", "-p", "lp-server", "-p", "lp-cli"]);
  }
  const target = process.env.CARGO_TARGET_DIR ?? join(ROOT, "target");
  const server = join(target, "debug", "lp-server");
  const logicproof = join(target, "debug", "logicproof");

  const tmp = mkdtempSync(join(tmpdir(), "lp-e2e-"));
  const inputs = join(tmp, "inputs");
  const press = join(inputs, "press");
  const fixture = join(ROOT, "crates/lp-safety/tests/projects/press");
  cpSync(fixture, join(press, "old"), { recursive: true });
  cpSync(fixture, join(press, "new"), { recursive: true });
  // The change under analysis: the release interlock of SF-03 becomes an OR.
  const main = join(press, "new/safety/SafetyMain.s7dcl");
  const before = readFileSync(main, "utf8");
  const after = before.replace(
    '"SafeData".out := #Enable AND "SafeData".release;',
    '"SafeData".out := #Enable OR "SafeData".release;',
  );
  if (after === before) throw new Error("press fixture changed: modification not applied");
  writeFileSync(main, after);
  copyFileSync(
    join(ROOT, "crates/lp-safety/tests/data/press-register.json"),
    join(press, "register.json"),
  );
  copyFileSync(
    join(ROOT, "crates/lp-safety/tests/data/press-hints.json"),
    join(press, "hints.json"),
  );

  mkdirSync(join(tmp, "keys"));
  run(logicproof, ["keygen", "--out", join(tmp, "keys/server")]);

  const port = await freePort();
  const base = `http://127.0.0.1:${port}`;
  const config = join(tmp, "server.json");
  writeFileSync(
    config,
    JSON.stringify({
      bind: `127.0.0.1:${port}`,
      data_dir: join(tmp, "data"),
      input_root: inputs,
      input_root_label: "the E2E input folder",
      signing_key: join(tmp, "keys/server.key"),
      web_dist: join(ROOT, "apps/web/dist"),
    }),
  );
  const users: [string, string, boolean][] = [
    ["admin", "Ada Admin", true],
    ["eng", "Erik Engineer", false],
    ["rev", "Rita Reviewer", false],
  ];
  for (const [username, name, admin] of users) {
    const args = ["user-add", "--config", config, "--username", username, "--display-name", name];
    run(server, admin ? [...args, "--admin"] : args, `${PASSWORD}\n`);
  }

  const log = openSync(join(tmp, "server.log"), "a");
  const child = spawn(server, ["serve", "--config", config], { stdio: ["ignore", log, log] });
  let pid: string;
  try {
    await waitForHealth(base);
    const admin = await signIn(base, "admin");
    const project = await call(base, admin, "POST", "/api/v1/projects", { name: "Press line 7" });
    pid = String(project.id);
    // The engineer may also approve in general, so the refusal below is the four-eyes rule.
    await call(base, admin, "PUT", `/api/v1/projects/${pid}/members/eng`, {
      roles: ["author", "safety-approver"],
    });
    await call(base, admin, "PUT", `/api/v1/projects/${pid}/members/rev`, {
      roles: ["safety-approver"],
    });
  } catch (e) {
    child.kill("SIGTERM");
    throw e;
  }

  process.env.LP_E2E_BASE_URL = base;
  process.env.LP_E2E_TMP = tmp;
  process.env.LP_E2E_PROJECT = pid;
  process.env.LP_E2E_LOGICPROOF = logicproof;

  return async () => {
    child.kill("SIGTERM");
    await new Promise((r) => child.once("exit", r));
    if (process.env.LP_E2E_KEEP === undefined) rmSync(tmp, { recursive: true, force: true });
  };
}
