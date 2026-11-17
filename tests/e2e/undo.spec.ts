import { test } from "./support/test";
import { BACKGROUND, FILL, drag, expectPixel, launch, open } from "./support/editor";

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
