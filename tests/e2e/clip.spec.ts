import { expect } from "@playwright/test";
import { test } from "./support/test";
import { BACKGROUND, click, expectPixel, launch, open } from "./support/editor";
import { expectEcho, field, run, selectInTree, value } from "./support/panel";

// Feature 032, US1: clip an element from the Position tab; the canvas shows the visible part.

test.use({ viewport: { width: 1600, height: 1000 } });

test("the clip row clips the element, outlines what shows and lets clicks through", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  // A wide rectangle on top of a tall one that lies under its right half.
  await run(page, "r = Rect(x=100, y=100, w=600, h=300); Rect(x=500, y=100, w=200, h=500)");
  await selectInTree(page, "rect1");

  // Editing the right side to 0.5 is echoed and the canvas shows the left half only.
  await field(page, "clip_right").click();
  await field(page, "clip_right").press("Control+a");
  await field(page, "clip_right").pressSequentially("0.5");
  await field(page, "clip_right").press("Enter");
  await expectEcho(page, "rect1.clip_right = 0.5");
  await expect(await value(page, "r.clip")).toHaveText("(0, 0, 0.5, 0)");
  await expectPixel(page, 200, 200, [0x96, 0x8a, 0xe0]);
  await expectPixel(page, 450, 200, BACKGROUND);

  // The selection shows the visible part as a fainter outline inside the full one.
  const outline = page.getByTestId("visible-outline");
  await expect(outline).toHaveCount(1);
  const visible = await outline.boundingBox();
  const full = await page.locator('[data-testid=selection-overlay] rect[data-element="rect1"]').first().boundingBox();
  expect(visible!.width).toBeCloseTo(full!.width / 2, -1);

  // A click on the hidden half selects what is underneath.
  await click(page, 600, 200);
  await expect(page.locator('[data-element-row="rect2"]')).toHaveAttribute("data-selected", "true");
  await editor.stop();
});

test("a clip over one is refused in the field", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=600, h=300)");
  await selectInTree(page, "rect1");
  const input = field(page, "clip_left");
  await input.click();
  await input.press("Control+a");
  await input.pressSequentially("1.5");
  await input.press("Enter");
  await expect(page.getByTestId("properties-panel").getByTestId("field-error").first()).toContainText("clip_left");
  await editor.stop();
});
