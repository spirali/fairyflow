import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./support/test";
import { FILL, expectPixel, launch, open, pixel, tempProject } from "./support/editor";
import { run } from "./support/panel";

// Feature 029, SC-001: a save shows on the slide within a second, five components rebuilt.

const prologue = (height: number) => `import fairyflow as ff
from fairyflow import Rect

@ff.component
def bar(c):
    c.add(Rect(w=c.w, h=${height}), at=(0, 0))
`;

test("a save shows on the slide within a second", { tag: "@timing" }, async ({ page }) => {
  const root = tempProject();
  mkdirSync(root, { recursive: true });
  const file = join(root, "prologue.py");
  writeFileSync(file, prologue(100));
  const editor = await launch(root);
  await open(page, editor);
  await page.getByTestId("trust-question").getByRole("button", { name: "Trust and run" }).click();
  await run(page, 'for i in range(5): Component("bar", x=100 + i * 300, y=200, w=200, h=400)');
  await expectPixel(page, 1400, 250, FILL);
  expect(await pixel(page, 1400, 450)).not.toEqual(FILL);

  // Measured from the write itself, the watcher's quiet window included.
  const written = Date.now();
  writeFileSync(file, prologue(350));
  await page.waitForFunction(
    (fill) => {
      const canvas = document.querySelector<HTMLCanvasElement>("[data-testid=slide-canvas]")!;
      const scale = canvas.width / 1920;
      const context = canvas.getContext("2d")!;
      // The last component of the five.
      const data = context.getImageData(Math.round(1400 * scale), Math.round(450 * scale), 1, 1).data;
      return fill.every((channel, i) => data[i] === channel);
    },
    FILL,
    { polling: "raf" },
  );
  const taken = Date.now() - written;
  console.log({ saveToSlideMs: taken });
  expect(taken).toBeLessThan(1000);
});
