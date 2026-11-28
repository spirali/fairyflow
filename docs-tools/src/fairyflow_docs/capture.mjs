// Captures the running editor for documentation screenshots (research R5).
//
// Usage: node capture.mjs <jobs.json>
// Each job is {url, typed, crop, out, scale}. Prints one JSON result per job:
// {"ok": true} or {"ok": false, "error": "..."}. Uses the Playwright and
// chromium the editor's browser tests already install in web/node_modules.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../../..");
const require = createRequire(join(repo, "web/package.json"));
const { chromium } = require("playwright");

const jobs = JSON.parse(readFileSync(process.argv[2], "utf8"));
const browser = await chromium.launch({ headless: process.env.FAIRYFLOW_HEADED !== "1" });
const results = [];
for (const job of jobs) {
  const page = await browser.newPage({
    viewport: { width: 1920, height: 1080 },
    deviceScaleFactor: job.scale,
    colorScheme: "dark",
  });
  try {
    await page.goto(job.url);
    await page.locator("[data-scene-row]").first().waitFor({ timeout: 15000 });
    // The first full frame of the slide is on the canvas.
    await page.waitForFunction(
      () => {
        const canvas = document.querySelector("[data-testid=slide-canvas]");
        return canvas !== null && canvas.width > 300;
      },
      null,
      { timeout: 15000 },
    );
    if (job.typed) {
      await page.getByTestId("console-prompt").locator(".cm-content").click();
      await page.keyboard.insertText(job.typed);
    }
    // Let the dry-run highlight and any thumbnails settle.
    await page.waitForTimeout(job.typed ? 700 : 400);
    if (job.crop) {
      const region = page.locator(`[data-docs-region="${job.crop}"]`);
      if ((await region.count()) === 0) throw new Error(`the editor has no ${job.crop} area on screen`);
      await region.first().screenshot({ path: job.out, animations: "disabled" });
    } else {
      await page.screenshot({ path: job.out, animations: "disabled" });
    }
    results.push({ ok: true });
  } catch (error) {
    results.push({ ok: false, error: String(error.message ?? error).split("\n")[0] });
  } finally {
    await page.close();
  }
}
await browser.close();
process.stdout.write(JSON.stringify(results));
