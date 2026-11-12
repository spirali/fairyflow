import { expect, test } from "@playwright/test";
import {
  BACKGROUND,
  FILL,
  drag,
  elementRow,
  expectFiles,
  expectPixel,
  launch,
  open,
  snapshot,
  waitForSceneSize,
} from "./support/editor";

test("a drag is undone in one step and redone", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [100, 100], [300, 300]);
  await page.keyboard.press("v");
  await drag(page, [200, 200], [1000, 800]);
  await expectPixel(page, 1000, 800, FILL);

  await page.keyboard.press("Control+z");
  await expectPixel(page, 1000, 800, BACKGROUND);
  await expectPixel(page, 200, 200, FILL);

  await page.keyboard.press("Control+Shift+z");
  await expectPixel(page, 1000, 800, FILL);
  await editor.stop();
});

test("a new edit discards the redo history", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await page.keyboard.press("r"); // again: locked for several rectangles
  await drag(page, [100, 100], [300, 300]);
  await drag(page, [500, 100], [700, 300]);
  await page.keyboard.press("Control+z");
  await expect(elementRow(page, "rect2")).toHaveCount(0);
  await drag(page, [900, 100], [1100, 300]);
  await page.keyboard.press("Control+Shift+z");
  await expect(elementRow(page, "rect3")).toBeVisible();
  await expect(elementRow(page, "rect2")).toHaveCount(0);
  await editor.stop();
});

test("undoing everything restores the files byte for byte", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  const before = snapshot(editor.project);
  await page.keyboard.press("r");
  await page.keyboard.press("r"); // again: locked for several rectangles
  await drag(page, [100, 100], [300, 300]);
  await drag(page, [500, 100], [700, 300]);
  await page.keyboard.press("v");
  await drag(page, [600, 200], [900, 700]);
  await waitForSceneSize(editor.project, "scene-1", 2);
  for (let i = 0; i < 3; i++) await page.keyboard.press("Control+z");
  await expectFiles(editor.project, before);
  await editor.stop();
});
