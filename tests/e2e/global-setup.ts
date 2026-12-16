// Starts a real lp-server with the built web app on a free loopback port, with synthetic
// inputs in a fresh temp folder: the press fixture as "old" and a copy with one changed
// operator as "new", plus a typed vendor-compare list. Only the administrator account is
// created here (offline `lp-server user-add`); the journey adds the other accounts, the
// project and the roles through the UI. No network access beyond 127.0.0.1; keys are
// generated per run.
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
/** Synthetic vendor-compare list as a person would type it from the vendor compare editor. */
export const VENDOR_LIST =
  '{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","source":"typed from the compare editor (E2E)","changed":[{"name":"SafetyMain"}]}\n';

export function run(cmd: string, args: string[], input?: string): string {
  const r = spawnSync(cmd, args, { cwd: ROOT, encoding: "utf8", input, stdio: "pipe" });
  if (r.status !== 0) {
    throw new Error(`${cmd} ${args.join(" ")} failed (${r.status}):\n${r.stdout}\n${r.stderr}`);
  }
  return r.stdout;
}

export function freePort(): Promise<number> {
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

export async function waitForHealth(base: string): Promise<void> {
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

export default async function globalSetup(): Promise<() => Promise<void>> {
  if (process.env.LP_E2E_SKIP_BUILD === undefined) {
    run("pnpm", ["--filter", "@logicproof/web", "build"]);
    // lp-server starts the sibling lp-analyzer binary for every analysis job; sso.spec.ts runs
    // the test-only mock identity provider (lp-oidc-mock, 127.0.0.1, throwaway keys).
    run("cargo", [
      "build",
      "--locked",
      "-p",
      "lp-server",
      "-p",
      "lp-analyzer",
      "-p",
      "lp-cli",
      "-p",
      "lp-oidc-mock",
    ]);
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

  writeFileSync(join(press, "vc.json"), VENDOR_LIST);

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
      // `just e2e-pg`: the same journeys with the server on a throwaway PostgreSQL
      // cluster (ADR-0044); the server reads the connection string from the variable.
      ...(process.env.LP_TEST_PG_URL
        ? { store: { kind: "postgres", url_env: "LP_TEST_PG_URL" } }
        : {}),
    }),
  );
  run(
    server,
    [
      "user-add",
      "--config",
      config,
      "--username",
      "admin",
      "--display-name",
      "Ada Admin",
      "--admin",
    ],
    `${PASSWORD}\n`,
  );

  const log = openSync(join(tmp, "server.log"), "a");
  const child = spawn(server, ["serve", "--config", config], { stdio: ["ignore", log, log] });
  try {
    await waitForHealth(base);
  } catch (e) {
    child.kill("SIGTERM");
    throw e;
  }

  process.env.LP_E2E_BASE_URL = base;
  process.env.LP_E2E_TMP = tmp;
  process.env.LP_E2E_LOGICPROOF = logicproof;
  process.env.LP_E2E_SERVER = server;
  process.env.LP_E2E_OIDC_MOCK = join(target, "debug", "lp-oidc-mock");

  return async () => {
    child.kill("SIGTERM");
    await new Promise((r) => child.once("exit", r));
    if (process.env.LP_E2E_KEEP === undefined) rmSync(tmp, { recursive: true, force: true });
  };
}
