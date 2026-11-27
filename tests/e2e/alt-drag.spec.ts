import { expect } from "@playwright/test";
import { test } from "./support/test";
import { launch, open, screen } from "./support/editor";
import { run, selectInTree, value } from "./support/panel";
import { lastEcho } from "./support/tools";

test.use({ viewport: { width: 1600, height: 1000 } });

test("Alt+drag moves the selection from anywhere on the slide", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=200, y=200, w=200, h=100); Rect(x=800, y=600, w=200, h=100)");
  await selectInTree(page, "rect1");

  // The press is on the other rectangle.
  const start = await screen(page, 900, 650);
  const end = await screen(page, 1000, 700);
  await page.keyboard.down("Alt");
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(end.x, end.y, { steps: 4 });
  await page.mouse.up();
  await page.keyboard.up("Alt");

  await expect.poll(() => lastEcho(page)).toMatch(/^rect1\.move\(/);
  await expect(await value(page, "round(rect1.left)")).toHaveText("300");
  await expect(await value(page, "round(rect2.left)")).toHaveText("800");
  await editor.stop();
});
