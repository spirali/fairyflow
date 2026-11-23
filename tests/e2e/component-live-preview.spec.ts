import { expect } from "@playwright/test";
import { test } from "./support/test";
import { run, selectInTree, start, value } from "./support/panel";

// Feature 024, FR-013: a slow generator does not stall a drag. The pointer keeps moving while the
// generator runs on a worker, and the commit regenerates from the final size.

const SLOW = `import time
@ff2.component
def slow(c):
    time.sleep(0.3)
    c.add(Rect(w=c.w, h=40, name="cell"), at=(0, 0))
`;

test("resizing a component with a slow generator keeps the pointer moving", async ({ page }) => {
  const editor = await start(page);
  await run(page, SLOW);
  await run(page, "e = Component(slow, x=100, y=100, w=200, h=100)");
  await selectInTree(page, "component1");
  const handle = page.getByTestId("resize-handle-r");
  await expect(handle).toBeVisible();
  const box = (await handle.boundingBox())!;
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  const began = Date.now();
  for (let i = 1; i <= 12; i++) await page.mouse.move(x + i * 8, y);
  const moving = Date.now() - began;
  // Twelve moves of 0.3 s each would take over three seconds if each waited for the generator.
  expect(moving).toBeLessThan(1500);
  await page.mouse.up();
  // The commit regenerates from the final size.
  await expect
    .poll(async () => Number(await (await value(page, "e.children[0].w")).textContent()))
    .toBeGreaterThan(250);
  await expect
    .poll(async () => Number(await (await value(page, "e.w")).textContent()))
    .toBeGreaterThan(250);
  await editor.stop();
});
