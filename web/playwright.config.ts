import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "../tests/e2e",
  fullyParallel: false,
  workers: 1,
  timeout: 30_000,
  reporter: "line",
  use: {
    headless: false,
    viewport: { width: 1920, height: 1080 },
    launchOptions: { args: ["--ozone-platform=wayland"] },
  },
});
