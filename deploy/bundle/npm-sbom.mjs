#!/usr/bin/env node
// CycloneDX 1.5 SBOM of the web app's production npm dependencies (the packages that end up in
// the built `web/` folder of the bundle), from `pnpm licenses list --json --prod` (pnpm is
// already a build prerequisite; no new tool, no network). Deterministic: sorted components,
// timestamp from SOURCE_DATE_EPOCH, serial number derived from the content.
//
// Usage (repo root): SOURCE_DATE_EPOCH=<s> node deploy/bundle/npm-sbom.mjs > web.cdx.json
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

const epoch = Number.parseInt(process.env.SOURCE_DATE_EPOCH ?? "", 10);
if (!Number.isFinite(epoch)) {
  console.error("npm-sbom: SOURCE_DATE_EPOCH must be set");
  process.exit(2);
}
const r = spawnSync(
  "pnpm",
  ["--filter", "@logicproof/web", "licenses", "list", "--json", "--prod"],
  { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 },
);
if (r.status !== 0) {
  console.error(`npm-sbom: pnpm licenses list failed: ${r.stderr}`);
  process.exit(2);
}
const byLicense = JSON.parse(r.stdout);
const web = JSON.parse(readFileSync("apps/web/package.json", "utf8"));

/** purl for an npm package (scope `@` percent-encoded, as the purl spec requires). */
function purl(name, version) {
  const n = name.startsWith("@") ? `%40${name.slice(1)}` : name;
  return `pkg:npm/${n}@${version}`;
}

const components = [];
for (const [license, pkgs] of Object.entries(byLicense)) {
  for (const p of pkgs) {
    for (const version of p.versions) {
      const c = {
        type: "library",
        "bom-ref": purl(p.name, version),
        name: p.name,
        version,
        purl: purl(p.name, version),
        licenses: [/[ ()]/.test(license) ? { expression: license } : { license: { id: license } }],
      };
      if (p.author) c.author = String(p.author);
      components.push(c);
    }
  }
}
components.sort((a, b) => (a["bom-ref"] < b["bom-ref"] ? -1 : a["bom-ref"] > b["bom-ref"] ? 1 : 0));

const bom = {
  bomFormat: "CycloneDX",
  specVersion: "1.5",
  version: 1,
  metadata: {
    timestamp: new Date(epoch * 1000).toISOString().replace(".000Z", "Z"),
    tools: [{ name: "pnpm licenses list", version: spawnSync("pnpm", ["--version"], { encoding: "utf8" }).stdout.trim() }],
    component: {
      type: "application",
      "bom-ref": `logicproof-web@${web.version}`,
      name: web.name,
      version: web.version,
      description: "LogicProof web app (built static files served by lp-server)",
    },
  },
  components,
};
const body = JSON.stringify(bom);
const h = createHash("sha256").update(body).digest("hex");
// RFC 4122 layout (version 5 style bits) from the content hash: same input, same serial.
const serial = `urn:uuid:${h.slice(0, 8)}-${h.slice(8, 12)}-5${h.slice(13, 16)}-a${h.slice(17, 20)}-${h.slice(20, 32)}`;
process.stdout.write(`${JSON.stringify({ ...bom, serialNumber: serial }, null, 2)}\n`);
