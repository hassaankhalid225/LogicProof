import { defineConfig } from "@playwright/test";

// Headless Chromium from the local Playwright browser folder (PLAYWRIGHT_BROWSERS_PATH);
// LP_E2E_CHROMIUM points at another Chromium binary. Nothing is downloaded at test time.
const executablePath = process.env.LP_E2E_CHROMIUM;

export default defineConfig({
  testDir: ".",
  testMatch: "*.spec.ts",
  globalSetup: "./global-setup.ts",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 120_000,
  reporter: [["list"]],
  use: {
    browserName: "chromium",
    headless: true,
    viewport: { width: 1440, height: 1000 },
    deviceScaleFactor: 2,
    locale: "en-GB",
    // Transitions are switched off so axe measures final colours, not a fading button.
    reducedMotion: "reduce",
    trace: "off",
    screenshot: "off",
    video: "off",
    ...(executablePath !== undefined ? { launchOptions: { executablePath } } : {}),
  },
});
