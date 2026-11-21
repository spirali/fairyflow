import { copyFileSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./support/test";
import { open, project200, screen, tempProject } from "./support/editor";
import { launch, repoRoot } from "./support/launch";

test.use({ viewport: { width: 1888, height: 1200 } });

interface Probe {
  moves: number[];
  latencies: number[];
}

test("dragging in the real editor meets SC-001", { tag: "@timing" }, async ({ page }) => {
  test.setTimeout(60_000);
  const editor = await launch(project200());
  await open(page, editor);
  const box = (await page.getByTestId("slide").boundingBox())!;
  expect(Math.round(box.width)).toBe(1280);

  await page.evaluate(() => {
    const probe: Probe = { moves: [], latencies: [] };
    (window as unknown as { probe: Probe }).probe = probe;
    document.addEventListener("pointermove", () => probe.moves.push(performance.now()), true);
    const original = CanvasRenderingContext2D.prototype.putImageData;
    CanvasRenderingContext2D.prototype.putImageData = function (
      this: CanvasRenderingContext2D,
      ...args: unknown[]
    ) {
      (original as (...a: unknown[]) => void).apply(this, args);
      const started = probe.moves.shift();
      probe.moves.length = 0;
      if (started !== undefined) {
        requestAnimationFrame(() => probe.latencies.push(performance.now() - started));
      }
    } as typeof CanvasRenderingContext2D.prototype.putImageData;
  });

  const start = await screen(page, 80, 80);
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  for (let i = 0; i < 400; i++) {
    const offset = 200 * Math.sin(i / 20);
    await page.mouse.move(start.x + 300 + offset, start.y + 200 + offset / 2);
    await page.waitForTimeout(8);
  }
  await page.mouse.up();
  await page.waitForTimeout(200);

  const latencies = await page.evaluate(
    () => (window as unknown as { probe: Probe }).probe.latencies,
  );
  await editor.stop();
  latencies.sort((a, b) => a - b);
  const under = latencies.filter((v) => v < 30).length / latencies.length;
  const report = {
    width: 1280,
    frames: latencies.length,
    p50: latencies[Math.floor(latencies.length * 0.5)],
    p95: latencies[Math.floor(latencies.length * 0.95)],
    max: latencies[latencies.length - 1],
    fraction_under_30ms: under,
  };
  const out = join(repoRoot, "docs2/decisions/benchmarks");
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, "drag-real-editor.json"), `${JSON.stringify(report, null, 2)}\n`);
  console.log(report);
  expect(latencies.length).toBeGreaterThan(100);
  expect(under).toBeGreaterThanOrEqual(0.95);
});

test("dragging on a slide with text, code and an image meets SC-004", { tag: "@timing" }, async ({ page }) => {
  test.setTimeout(90_000);
  const root = tempProject();
  mkdirSync(join(root, "assets"), { recursive: true });
  copyFileSync(
    join(repoRoot, "tests/fixtures/content/gradient.png"),
    join(root, "assets/gradient.png"),
  );
  // Ten more files, so dragging is measured while files are watched (SC-007 of feature 006).
  for (let i = 0; i < 10; i++) {
    copyFileSync(
      join(repoRoot, "tests/fixtures/content/gradient.png"),
      join(root, `assets/watched${i}.png`),
    );
  }
  const editor = await launch(root);
  await open(page, editor);
  const source = Array.from({ length: 20 }, (_, i) => `let value${i} = ${i};`).join("\\n");
  const command = [
    'Text("A title with <text color=\'red\'>styled</text> words", x=80, y=20)',
    `Code("fn main() {\\n${source}\\n}", language="rust", x=900, y=100, size=26)`,
    'Image("assets/gradient.png", x=80, y=800, w=256)',
    "for i in range(50): Rect(x=80 + (i % 10) * 80, y=150 + (i // 10) * 90, w=70, h=70)",
    'for i in range(10): Image(f"assets/watched{i}.png", x=1760, y=100 + i * 60, w=40)',
    "moving = Rect(x=500, y=800, w=120, h=120)",
  ].join("\n");
  const prompt = page.getByTestId("console-prompt").locator(".cm-content");
  await prompt.click();
  await page.keyboard.insertText(command);
  await page.keyboard.press("Shift+Enter");
  await expect(page.getByTestId("console-log")).toContainText("created 64 elements");

  await page.evaluate(() => {
    const probe: Probe = { moves: [], latencies: [] };
    (window as unknown as { probe: Probe }).probe = probe;
    document.addEventListener("pointermove", () => probe.moves.push(performance.now()), true);
    const original = CanvasRenderingContext2D.prototype.putImageData;
    CanvasRenderingContext2D.prototype.putImageData = function (
      this: CanvasRenderingContext2D,
      ...args: unknown[]
    ) {
      (original as (...a: unknown[]) => void).apply(this, args);
      const started = probe.moves.shift();
      probe.moves.length = 0;
      if (started !== undefined) {
        requestAnimationFrame(() => probe.latencies.push(performance.now() - started));
      }
    } as typeof CanvasRenderingContext2D.prototype.putImageData;
  });

  const start = await screen(page, 560, 860);
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  for (let i = 0; i < 400; i++) {
    const offset = 120 * Math.sin(i / 20);
    await page.mouse.move(start.x + 120 + offset, start.y - 40 + offset / 3);
    await page.waitForTimeout(8);
  }
  await page.mouse.up();
  await page.waitForTimeout(200);

  const latencies = await page.evaluate(
    () => (window as unknown as { probe: Probe }).probe.latencies,
  );
  await editor.stop();
  latencies.sort((a, b) => a - b);
  const under = latencies.filter((v) => v < 30).length / latencies.length;
  const report = {
    frames: latencies.length,
    p50: latencies[Math.floor(latencies.length * 0.5)],
    p95: latencies[Math.floor(latencies.length * 0.95)],
    max: latencies[latencies.length - 1],
    fraction_under_30ms: under,
  };
  const out = join(repoRoot, "docs2/decisions/benchmarks");
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, "drag-rich-slide.json"), `${JSON.stringify(report, null, 2)}\n`);
  console.log(report);
  expect(latencies.length).toBeGreaterThan(100);
  expect(under).toBeGreaterThanOrEqual(0.95);
});

test("dragging a node of a 500-node path stays within the budget (feature 008, SC-003)", { tag: "@timing" }, async ({
  page,
}) => {
  test.setTimeout(90_000);
  const editor = await launch(tempProject());
  await open(page, editor);
  const prompt = page.getByTestId("console-prompt").locator(".cm-content");
  await prompt.click();
  // A zigzag of 500 nodes across the slide; node 250 sits at (960, 400).
  await page.keyboard.insertText(
    "p = Path([(i * 3.6, 0 if i % 2 else 80) for i in range(500)], x=60, y=400, stroke_width=3)\np.select()",
  );
  await page.keyboard.press("Shift+Enter");
  await expect(prompt).not.toContainText("Path(");
  const node = await screen(page, 960, 400);
  await page.mouse.dblclick(node.x, node.y);
  await expect(page.getByTestId("canvas-hint")).toContainText("nodes");

  await page.evaluate(() => {
    const probe: Probe = { moves: [], latencies: [] };
    (window as unknown as { probe: Probe }).probe = probe;
    document.addEventListener("pointermove", () => probe.moves.push(performance.now()), true);
    const original = CanvasRenderingContext2D.prototype.putImageData;
    CanvasRenderingContext2D.prototype.putImageData = function (
      this: CanvasRenderingContext2D,
      ...args: unknown[]
    ) {
      (original as (...a: unknown[]) => void).apply(this, args);
      const started = probe.moves.shift();
      probe.moves.length = 0;
      if (started !== undefined) {
        requestAnimationFrame(() => probe.latencies.push(performance.now() - started));
      }
    } as typeof CanvasRenderingContext2D.prototype.putImageData;
  });

  const start = await screen(page, 960, 400);
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  for (let i = 0; i < 300; i++) {
    const offset = 150 * Math.sin(i / 20);
    await page.mouse.move(start.x + offset, start.y + 100 + offset / 2);
    await page.waitForTimeout(8);
  }
  await page.mouse.up();
  await page.waitForTimeout(200);

  const latencies = await page.evaluate(
    () => (window as unknown as { probe: Probe }).probe.latencies,
  );
  await editor.stop();
  latencies.sort((a, b) => a - b);
  const under = latencies.filter((v) => v < 30).length / latencies.length;
  const report = {
    nodes: 500,
    frames: latencies.length,
    p50: latencies[Math.floor(latencies.length * 0.5)],
    p95: latencies[Math.floor(latencies.length * 0.95)],
    max: latencies[latencies.length - 1],
    fraction_under_30ms: under,
  };
  const out = join(repoRoot, "docs2/decisions/benchmarks");
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, "drag-path-nodes.json"), `${JSON.stringify(report, null, 2)}\n`);
  console.log(report);
  expect(latencies.length).toBeGreaterThan(80);
  expect(under).toBeGreaterThanOrEqual(0.95);
});

test("dragging an element that a Python function reads meets SC-003", { tag: "@timing" }, async ({ page }) => {
  test.setTimeout(90_000);
  const editor = await launch(tempProject());
  await open(page, editor);
  const { run } = await import("./support/timeline");
  // A function that costs about 0.5 ms per call, as the plan's budget assumes.
  await run(
    page,
    `import time
@ff2.function
def follow(x):
    end = time.perf_counter() + 0.0005
    while time.perf_counter() < end:
        pass
    return x + 200`,
  );
  await run(
    page,
    `src = Rect(x=40, y=40, w=100, h=100, name="src")
dot = Rect(x=400, y=40, w=60, h=60, name="dot")
dot.x = expr("follow(src.x)")`,
  );
  await page.evaluate(() => {
    const probe: Probe = { moves: [], latencies: [] };
    (window as unknown as { probe: Probe }).probe = probe;
    document.addEventListener("pointermove", () => probe.moves.push(performance.now()), true);
    const original = CanvasRenderingContext2D.prototype.putImageData;
    CanvasRenderingContext2D.prototype.putImageData = function (
      this: CanvasRenderingContext2D,
      ...args: unknown[]
    ) {
      (original as (...a: unknown[]) => void).apply(this, args);
      const started = probe.moves.shift();
      probe.moves.length = 0;
      if (started !== undefined) {
        requestAnimationFrame(() => probe.latencies.push(performance.now() - started));
      }
    } as typeof CanvasRenderingContext2D.prototype.putImageData;
  });
  const start = await screen(page, 80, 80);
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  for (let i = 0; i < 300; i++) {
    const offset = 150 * Math.sin(i / 20);
    await page.mouse.move(start.x + 100 + offset, start.y + 80 + offset / 2);
    await page.waitForTimeout(8);
  }
  await page.mouse.up();
  await page.waitForTimeout(200);
  const latencies = await page.evaluate(
    () => (window as unknown as { probe: Probe }).probe.latencies,
  );
  await editor.stop();
  latencies.sort((a, b) => a - b);
  const under = latencies.filter((v) => v < 30).length / latencies.length;
  const report = {
    frames: latencies.length,
    p50: latencies[Math.floor(latencies.length * 0.5)],
    p95: latencies[Math.floor(latencies.length * 0.95)],
    max: latencies[latencies.length - 1],
    fraction_under_30ms: under,
  };
  const out = join(repoRoot, "docs2/decisions/benchmarks");
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, "drag-with-function.json"), `${JSON.stringify(report, null, 2)}\n`);
  console.log(report);
  expect(latencies.length).toBeGreaterThan(100);
  // The same threshold as the case without functions.
  expect(under).toBeGreaterThanOrEqual(0.95);
});
