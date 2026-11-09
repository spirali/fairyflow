import { defineConfig } from "@playwright/test";

const headed = Boolean(process.env.FF2_HEADED);

export default defineConfig({
  testDir: "../tests/e2e",
  fullyParallel: false,
  workers: 1,
  timeout: 30_000,
  reporter: "line",
  use: {
    // Headless by default, so that tests do not open windows and take the focus.
    // FF2_HEADED=1 runs them in real Wayland windows, for validating on the desktop.
    headless: !headed,
    viewport: { width: 1920, height: 1080 },
    launchOptions: headed ? { args: ["--ozone-platform=wayland"] } : {},
  },
});
