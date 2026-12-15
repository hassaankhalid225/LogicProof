#!/usr/bin/env node
// npm dependency licence gate (SECURE_DEVELOPMENT DP-1, POLICIES_DRAFT §2.1, ADR-0014).
//
// - Production dependencies (shipped in the web bundle) must be on the POLICIES_DRAFT §2.1
//   allow-list. No exceptions.
// - Development/test-only dependencies (never shipped) must be on the allow-list too, or be
//   listed by name in DEV_ONLY_PENDING_APPROVAL below. Each entry there is a permissive
//   licence outside §2.1 that still needs the written approval POLICIES_DRAFT §2.2 asks for;
//   the script prints a reminder for every one it sees.
//
// Usage: node tools/license-check/check-npm-licenses.mjs   (run from the repo root)
import { spawnSync } from "node:child_process";

const ALLOWED = new Set([
  "MIT",
  "Apache-2.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "ISC",
  "Zlib",
  "MPL-2.0", // file-level copyleft: unmodified dependency only
  "Unicode-3.0",
  "Unicode-DFS-2016",
]);

// package name -> licence; dev/test only; approval pending (log in docs/legal/OPEN_QUESTIONS.md).
const DEV_ONLY_PENDING_APPROVAL = new Map([
  ["lru-cache", "BlueOak-1.0.0"], // transitive dev dependency of the test toolchain (jsdom)
]);

/** Evaluates a simple SPDX expression: "A OR B" passes if any side passes, "A AND B" if all do. */
function spdxAllowed(expr, isAllowed) {
  const e = expr.trim().replace(/^\((.*)\)$/, "$1").trim();
  if (/\s+OR\s+/.test(e)) return e.split(/\s+OR\s+/).some((p) => spdxAllowed(p, isAllowed));
  if (/\s+AND\s+/.test(e)) return e.split(/\s+AND\s+/).every((p) => spdxAllowed(p, isAllowed));
  return isAllowed(e);
}

function listLicenses(extraArgs) {
  const result = spawnSync("pnpm", ["licenses", "list", "--json", "-r", ...extraArgs], {
    encoding: "utf8",
    shell: process.platform === "win32",
    maxBuffer: 64 * 1024 * 1024,
  });
  if (result.status !== 0) {
    console.error(result.stderr || result.stdout);
    process.exit(2);
  }
  const byLicense = JSON.parse(result.stdout || "{}");
  const packages = [];
  for (const [license, pkgs] of Object.entries(byLicense)) {
    for (const pkg of pkgs) {
      packages.push({ name: pkg.name, versions: pkg.versions ?? [], license });
    }
  }
  return packages;
}

const prod = listLicenses(["--prod"]);
const all = listLicenses([]);
const prodNames = new Set(prod.map((p) => p.name));
const failures = [];
const pending = [];

for (const pkg of prod) {
  if (!spdxAllowed(pkg.license, (l) => ALLOWED.has(l))) {
    failures.push(`production: ${pkg.name}@${pkg.versions.join(",")} is ${pkg.license}`);
  }
}
for (const pkg of all) {
  if (prodNames.has(pkg.name)) continue;
  if (spdxAllowed(pkg.license, (l) => ALLOWED.has(l))) continue;
  if (DEV_ONLY_PENDING_APPROVAL.get(pkg.name) === pkg.license) {
    pending.push(`${pkg.name}@${pkg.versions.join(",")} (${pkg.license})`);
    continue;
  }
  failures.push(`dev-only: ${pkg.name}@${pkg.versions.join(",")} is ${pkg.license}`);
}

console.log(`npm licences: ${prod.length} production and ${all.length} total packages checked.`);
for (const p of pending) {
  console.log(`  NOTE dev-only, approval pending (POLICIES_DRAFT §2.2): ${p}`);
}
if (failures.length > 0) {
  console.error("npm licence check FAILED:");
  for (const f of failures) console.error(`  ${f}`);
  process.exit(1);
}
console.log("npm licence check passed.");
