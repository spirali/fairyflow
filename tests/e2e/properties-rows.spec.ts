import { expect } from "@playwright/test";
import { test } from "./support/test";
import { expectEcho, field, panelRow, rowHint, run, selectInTree, showing, start, typeInRow, undo, value } from "./support/panel";

// Feature 019 (quickstart): the source glyph, the label menu and the spreadsheet-style field.

async function rects(page: import("@playwright/test").Page) {
  await run(page, "Rect(x=100, y=100, w=200, h=100, name='a')");
  await run(page, "Rect(x=100, y=300, w=100, h=50, name='b')");
}

test("the first key is made from the label menu, in one undo step", async ({ page }) => {
  const editor = await start(page);
  await rects(page);
  await selectInTree(page, "rect2");
  await expect(panelRow(page, "x")).toHaveAttribute("data-source", "static");
  await page.getByTestId("label-x").click();
  await page.getByTestId("menu-add-key-x").click();
  await expectEcho(page, 'rect2.key("x")');
  await expect(panelRow(page, "x")).toHaveAttribute("data-source", "on_key");
  await undo(page);
  await expect(panelRow(page, "x")).toHaveAttribute("data-source", "static");
  await editor.stop();
});

test("a bound row offers no key, and its menu unbinds or selects the source", async ({ page }) => {
  const editor = await start(page);
  await rects(page);
  await selectInTree(page, "rect2");
  await typeInRow(page, "w", "=a.w / 2");
  await expect(panelRow(page, "w")).toHaveAttribute("data-source", "bound");
  await page.getByTestId("label-w").click();
  await expect(page.getByTestId("menu-add-key-w")).toHaveCount(0);
  await expect(page.getByTestId("menu-unbind-w")).toBeVisible();
  await page.getByTestId("menu-select-source-w").click();
  // The source, `a`, is selected now.
  await expect(page.getByTestId("properties-panel")).toContainText(/^arect/);
  await editor.stop();
});

test("a combined row shows mixed and has a submenu for each part", async ({ page }) => {
  const editor = await start(page);
  await run(page, "s = Rect(x=100, y=100, w=100, h=100, stroke='white', stroke_width=2)");
  await run(page, "s.key(stroke_width=6, at=0)");
  await selectInTree(page, "rect1");
  await showing(page, panelRow(page, "stroke"));
  await expect(panelRow(page, "stroke")).toHaveAttribute("data-source", "mixed");
  await page.getByTestId("label-stroke").click();
  await expect(page.getByTestId("menu-part-stroke_color")).toBeVisible();
  await expect(page.getByTestId("menu-part-stroke_width")).toBeVisible();
  await editor.stop();
});

test("the label does not scrub, opacity takes a percentage and shows no percent hint", async ({ page }) => {
  const editor = await start(page);
  await rects(page);
  await selectInTree(page, "rect2");
  const label = page.getByTestId("label-x");
  const box = (await label.boundingBox())!;
  await page.mouse.move(box.x + 4, box.y + 4);
  await page.mouse.down();
  await page.mouse.move(box.x + 54, box.y + 4);
  await page.mouse.up();
  await page.keyboard.press("Escape");
  await expect(field(page, "x")).toHaveValue("100");
  await expect(await value(page, "b.x")).toHaveText("100");
  await expect(rowHint(page, "opacity")).toHaveCount(0);
  await typeInRow(page, "opacity", "50%");
  await expectEcho(page, "rect2.opacity = 0.5");
  await editor.stop();
});
