import { fileURLToPath } from "node:url";
import { defineConfig } from "@playwright/test";

const headed = Boolean(process.env.FAIRYFLOW_HEADED);

// Text measures the same on every machine: the editors and browsers the tests start see only the
// fonts in tests/fixtures/fonts.
process.env.FONTCONFIG_FILE = fileURLToPath(
  new URL("../tests/fixtures/fonts.conf", import.meta.url),
);

export default defineConfig({
  testDir: "../tests/e2e",
  // Every test starts its own editor on its own temporary project, so tests run in parallel.
  // Each editor and browser holds inotify instances, which Linux limits to 128 per user by
  // default, shared with the desktop; more workers run out and file watching fails.
  fullyParallel: true,
  workers: 4,
  // Under parallel load a few UI tests race (see the report's "flaky" count): a test that passes
  // only on its retry is reported as flaky, not hidden. Fix the race rather than add retries.
  retries: 1,
  timeout: 30_000,
  reporter: "line",
  use: {
    // Headless by default, so that tests do not open windows and take the focus.
    // FAIRYFLOW_HEADED=1 runs them in real Wayland windows, for validating on the desktop.
    headless: !headed,
    viewport: { width: 1920, height: 1080 },
    launchOptions: headed ? { args: ["--ozone-platform=wayland"] } : {},
  },
  projects: [
    { name: "chromium", grepInvert: /@timing/ },
    // The present window also runs in Firefox (one-time setup:
    // npm --prefix web run playwright -- install firefox).
    {
      name: "firefox",
      testMatch: /present\.spec\.ts/,
      grepInvert: /@timing/,
      use: { browserName: "firefox", launchOptions: {} },
    },
    // Tests tagged @timing measure wall-clock budgets, so they run one at a time on an
    // otherwise idle machine, after the parallel run.
    {
      name: "timing",
      grep: /@timing/,
      workers: 1,
      retries: 0,
      dependencies: ["chromium", "firefox"],
    },
  ],
});
