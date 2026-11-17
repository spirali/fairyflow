import { expect } from "@playwright/test";
import { test } from "./support/test";
import { drag, elementRow, launch, open, screen } from "./support/editor";
import { run, selectInTree, value } from "./support/panel";
import { lastEcho } from "./support/tools";

test.use({ viewport: { width: 1600, height: 1000 } });

/** Shift held once the drag has started: Shift at the press would extend the selection. */
async function shiftDrag(page: import("@playwright/test").Page, from: [number, number], to: [number, number]) {
  const start = await screen(page, ...from);
  const end = await screen(page, ...to);
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.keyboard.down("Shift");
  await page.mouse.move((start.x + end.x) / 2, (start.y + end.y) / 2, { steps: 4 });
  await page.mouse.move(end.x, end.y, { steps: 4 });
  await page.mouse.up();
  await page.keyboard.up("Shift");
}

test("Wrap in column from Ctrl+G orders by position and stays in place (US5)", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Text('Second', x=200, y=300); Text('First', x=200, y=150); Text('Third', x=200, y=450)");
  await selectInTree(page, "text1", "text2", "text3");
  await page.getByTestId("slide").focus();
  await page.keyboard.press("Control+g");
  await page.getByTestId("group-menu").locator('[data-action="wrap.column"]').click();
  await expect.poll(() => lastEcho(page)).toMatch(/^Column\(text2, text1, text3(, gap=\d+)?\)$/);
  await expect(elementRow(page, "column1")).toBeVisible();
  await expect(await value(page, "round(column1.top.y)")).toHaveText("150");
  await editor.stop();
});

test("drop into a column at a position; Shift keeps it on top", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Column(Rect(w=200, h=80), Rect(w=200, h=80), Rect(w=200, h=80), gap=40, x=200, y=200)");
  await run(page, "Rect(x=900, y=600, w=100, h=60, name='extra')");
  await selectInTree(page, "rect4");
  // Between the first (200–280) and the second (320–400) child.
  await drag(page, [950, 630], [300, 300]);
  await expect.poll(() => lastEcho(page)).toBe("column1.add(rect4, 1)");
  await expect(await value(page, "column1.children[1].id")).toHaveText("rect4");

  await run(page, "Rect(x=900, y=600, w=100, h=60)");
  await selectInTree(page, "rect5");
  await shiftDrag(page, [950, 630], [300, 300]);
  await expect.poll(() => lastEcho(page)).toMatch(/^rect5\.move\(/);
  await expect(await value(page, "rect5.parent")).toHaveText("None");
  await editor.stop();
});

test("a child dragged out leaves; dragged inside reorders; a relation shows its notice", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Column(Rect(w=200, h=80), Rect(w=200, h=80), Rect(w=200, h=80), gap=40, x=200, y=200)");
  await selectInTree(page, "rect2");
  await drag(page, [300, 360], [1000, 700]);
  await expect.poll(() => lastEcho(page)).toMatch(/^column1\.remove\(rect2\)\nrect2\.place\(/);
  await expect(await value(page, "rect2.parent")).toHaveText("None");

  // Past the middle of rect3 (320–400), so rect1 goes after it.
  await selectInTree(page, "rect1");
  await drag(page, [300, 240], [300, 390]);
  await expect.poll(() => lastEcho(page)).toBe("column1.move_child(rect1, 1)");

  await run(page, "anchor = Rect(x=900, y=200, w=100, h=60); follower = Rect(w=100, h=60); follower.left = anchor.right + (10, 0)");
  await selectInTree(page, "rect5");
  await drag(page, [1050, 230], [300, 280]);
  await expect(page.getByText("relation removed")).toBeVisible();
  await editor.stop();
});

test("Wrap in column works across parents, Group is disabled with its reason", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=100, y=100); Group(Rect(x=500, y=500), Rect(x=700, y=500))");
  await selectInTree(page, "rect1", "rect2");
  await page.getByTestId("slide").focus();
  await page.keyboard.press("Control+g");
  const menu = page.getByTestId("group-menu");
  const group = menu.locator('[data-action="group"]');
  await expect(group).toHaveAttribute("data-disabled", "");
  await expect(group).toHaveAttribute("title", "Select two or more elements in the same parent.");
  await menu.locator('[data-action="wrap.column"]').click();
  await expect.poll(() => lastEcho(page)).toMatch(/^Column\(rect1, rect2/);
  await expect(await value(page, "rect2.parent")).toHaveText("<group column1>");
  await editor.stop();
});
