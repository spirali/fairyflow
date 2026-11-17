import { copyFileSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./support/test";
import { launch, open, repoRoot, tempProject } from "./support/editor";
import { focusCanvas, run } from "./support/timeline";

test.use({ viewport: { width: 1888, height: 1200 } });

const DURATION_MS = 3000;
const FRAME_MS = 1000 / 30;

test("playback keeps up at 30 frames per second on a rich slide (SC-004)", { tag: "@timing" }, async ({ page }) => {
  test.setTimeout(60_000);
  const root = tempProject();
  mkdirSync(join(root, "assets"), { recursive: true });
  copyFileSync(
    join(repoRoot, "tests/fixtures/content/gradient.png"),
    join(root, "assets/gradient.png"),
  );
  const editor = await launch(root);
  await open(page, editor);
  const source = Array.from({ length: 20 }, (_, i) => `let value${i} = ${i};`).join("\\n");
  await run(
    page,
    [
      'Text("A title with <text color=\'red\'>styled</text> words", x=80, y=20)',
      `Code("fn main() {\\n${source}\\n}", language="rust", x=1000, y=100, size=26)`,
      'Image("assets/gradient.png", x=80, y=800, w=256)',
      "for i in range(50): Rect(x=80 + (i % 10) * 80, y=150 + (i // 10) * 90, w=70, h=70)",
      "for i in range(10):",
      "    r = Rect(x=60 + (i % 5) * 380, y=650 + (i // 5) * 200, w=70, h=70)",
      '    r.key(x=r.x, at=0, ease="ease-in-out")',
      '    r.key(x=r.x + 200, at=3, ease="ease-in-out")',
      "    r.key(rotation=0, at=0)",
      "    r.key(rotation=90, at=3)",
      "    r.key(opacity=0.3, at=0)",
      "    r.key(opacity=1, at=3)",
      "playhead.go(1, 0)",
    ].join("\n"),
  );
  await focusCanvas(page);
  await page.keyboard.press("Home");
  await page.waitForTimeout(300);

  // Each new frame number in the readout is one distinct moment shown.
  await page.evaluate(() => {
    const probe = { shown: [] as [string, number][] };
    (window as unknown as { probe: typeof probe }).probe = probe;
    const readout = document.querySelector("[data-testid=timeline-readout]")!;
    new MutationObserver(() => {
      probe.shown.push([readout.textContent ?? "", performance.now()]);
    }).observe(readout, { childList: true, characterData: true, subtree: true });
  });

  await page.keyboard.press("Space");
  await expect(page.getByTestId("timeline-readout")).toHaveText("f 090 / 090", { timeout: 6000 });
  await page.waitForTimeout(200);

  const shown = await page.evaluate(
    () =>
      (window as unknown as { probe: { shown: [string, number][] } }).probe.shown,
  );
  await editor.stop();
  const distinct = new Set(shown.map(([text]) => text)).size;
  // The first change comes one frame after the start.
  const elapsed = shown[shown.length - 1][1] - shown[0][1] + FRAME_MS;
  const expected = Math.floor(DURATION_MS / FRAME_MS);
  const report = {
    frames: distinct,
    expected_frames: expected,
    fraction_shown: distinct / expected,
    elapsed_ms: elapsed,
    overrun_ms: elapsed - DURATION_MS,
  };
  const out = join(repoRoot, "docs2/decisions/benchmarks");
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, "playback-real-editor.json"), `${JSON.stringify(report, null, 2)}\n`);
  console.log(report);
  expect(report.fraction_shown).toBeGreaterThanOrEqual(0.95);
  expect(Math.abs(report.overrun_ms)).toBeLessThanOrEqual(100);
});
