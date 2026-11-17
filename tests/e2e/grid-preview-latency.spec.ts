import { expect } from "@playwright/test";
import { test } from "./support/test";
import { open } from "./support/editor";
import { launch } from "./support/launch";
import { run, selectInTree } from "./support/panel";

test.use({ viewport: { width: 1888, height: 1200 } });

interface Probe {
  started: number | null;
  latencies: number[];
}

/**
 * Research R-12 / SC-004: an Arrange in grid field change reaches the canvas within 50 ms (p95),
 * through a dry run of the real `grid()` command. Timed from the field's input event to the
 * frame that shows the new preview. Needs the Python console, so it is not a crates/bench case.
 */
test("the grid preview follows a field change within 50 ms", { tag: "@timing" }, async ({ page }) => {
  test.setTimeout(120_000);
  const editor = await launch();
  await open(page, editor);
  await run(page, "for i in range(12): Rect(x=i*40, y=i*30, w=80, h=60)");
  await selectInTree(page, ...Array.from({ length: 12 }, (_, i) => `rect${i + 1}`));
  await page.getByTestId("strip-grid").click();
  const gap = page.getByLabel("Gap x");
  await expect(gap).toBeVisible();
  await page.evaluate(() => {
    const probe: Probe = { started: null, latencies: [] };
    (window as unknown as { probe: Probe }).probe = probe;
    document.addEventListener("input", () => (probe.started = performance.now()), true);
    const original = CanvasRenderingContext2D.prototype.putImageData;
    CanvasRenderingContext2D.prototype.putImageData = function (
      this: CanvasRenderingContext2D,
      ...args: unknown[]
    ) {
      (original as (...a: unknown[]) => void).apply(this, args);
      const started = probe.started;
      if (started !== null) {
        probe.started = null;
        requestAnimationFrame(() => probe.latencies.push(performance.now() - started));
      }
    } as typeof CanvasRenderingContext2D.prototype.putImageData;
  });
  for (let i = 0; i < 50; i++) {
    await gap.fill(String(10 + (i % 10) * 4));
    await page.waitForTimeout(200);
  }
  const latencies = await page.evaluate(
    () => (window as unknown as { probe: Probe }).probe.latencies,
  );
  latencies.sort((a, b) => a - b);
  const p50 = latencies[Math.floor(latencies.length * 0.5)];
  const p95 = latencies[Math.floor(latencies.length * 0.95)];
  console.log(`grid preview: n=${latencies.length} p50=${p50.toFixed(1)} ms p95=${p95.toFixed(1)} ms`);
  expect(latencies.length).toBeGreaterThan(40);
  expect(p95).toBeLessThan(50);
  await editor.stop();
});
