import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// Static SPA served by lp-server from the same origin (ADR-0008). No CDN, no external assets.
export default defineConfig({
  plugins: [react()],
  build: {
    outDir: "dist",
    sourcemap: false,
    // Keep assets as files so the strict CSP (no data: scripts) holds.
    assetsInlineLimit: 0,
  },
  server: {
    // Locale files live at the repo root and are shared with the Rust crates (ADR-0017).
    fs: { allow: ["../.."] },
    // `just web-dev`: API calls go to a local lp-server (loopback only, never a remote host).
    proxy: { "/api": { target: "http://127.0.0.1:8080", changeOrigin: false } },
  },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.{ts,tsx}"],
    setupFiles: ["src/test/setup.ts"],
  },
});
