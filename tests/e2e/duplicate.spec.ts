import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { elementRow, launch, open, sceneNames, screen } from "./support/editor";
import { run, selectInTree, undo, value } from "./support/panel";
import { echoes, lastEcho } from "./support/tools";

// Feature 016, US1: Ctrl+D, `duplicate()` and Ctrl+drag.

async function treeIds(page: Page): Promise<(string | null)[]> {
  return page
    .locator("[data-element-row]")
    .evaluateAll((rows) => rows.map((row) => row.getAttribute("data-element-row")));
}

/** Drags with Ctrl pressed once the press is over, so the press does not extend the selection. */
async function ctrlDrag(
  page: Page,
  from: [number, number],
  to: [number, number],
  releaseCtrlAt: "never" | "before-end" = "never",
) {
  const start = await screen(page, ...from);
  const end = await screen(page, ...to);
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.keyboard.down("Control");
  await page.mouse.move((start.x + end.x) / 2, (start.y + end.y) / 2, { steps: 4 });
  if (releaseCtrlAt === "before-end") await page.keyboard.up("Control");
  await page.mouse.move(end.x, end.y, { steps: 4 });
  await page.mouse.up();
  if (releaseCtrlAt === "never") await page.keyboard.up("Control");
}

test("Ctrl+D duplicates the selected element in place and echoes it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=200, h=100, name='box'); Rect(x=500, y=100, w=50, h=50)");
  await selectInTree(page, "rect1");
  await page.getByTestId("slide").focus();
  await page.keyboard.press("Control+d");
  await expect.poll(() => lastEcho(page)).toBe("rect1.duplicate()");
  await expect.poll(() => treeIds(page)).toEqual(["rect1", "rect3", "rect2"]);
  await expect(elementRow(page, "rect3")).toHaveAttribute("data-selected", "true");
  await expect(await value(page, "(rect3.x, rect3.y, rect3.w, rect3.h)")).toHaveText("(100, 100, 200, 100)");
  // One undo step.
  await undo(page);
  await expect.poll(() => treeIds(page)).toEqual(["rect1", "rect2"]);
  await editor.stop();
});

test("Ctrl+D with the scene list focused, or nothing selected, still duplicates the scene", async ({
  page,
}) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=200, h=100)");
  await selectInTree(page, "rect1");
  await page.locator("[data-scene-row]").first().click();
  await page.keyboard.press("Control+d");
  await expect.poll(() => sceneNames(page).then((names) => names.length)).toBe(2);
  expect(await treeIds(page)).not.toContain("rect2");

  // Nothing selected, canvas focused: the scene again.
  const empty = await screen(page, 1500, 900);
  await page.mouse.click(empty.x, empty.y);
  await expect(page.locator("[data-element-row][data-selected]")).toHaveCount(0);
  await page.getByTestId("slide").focus();
  await page.keyboard.press("Control+d");
  await expect.poll(() => sceneNames(page).then((names) => names.length)).toBe(3);
  await editor.stop();
});

test("Ctrl+drag leaves the original and drops a selected copy", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=200, h=100)");
  await selectInTree(page, "rect1");
  await ctrlDrag(page, [200, 150], [400, 150]);
  await expect.poll(() => lastEcho(page)).toBe("rect1.duplicate().move(200, 0)");
  await expect.poll(() => treeIds(page)).toEqual(["rect1", "rect2"]);
  await expect(await value(page, "(rect1.x, rect2.x)")).toHaveText("(100, 300)");
  await expect(elementRow(page, "rect2")).toHaveAttribute("data-selected", "true");
  await editor.stop();
});

test("releasing Ctrl before the mouse makes it an ordinary move", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=200, h=100)");
  await selectInTree(page, "rect1");
  await ctrlDrag(page, [200, 150], [400, 150], "before-end");
  await expect.poll(() => lastEcho(page)).toBe("rect1.move(200, 0)");
  await expect.poll(() => treeIds(page)).toEqual(["rect1"]);
  await editor.stop();
});

test("Ctrl+click on a selected element leaves the selection unless the pointer moves", async ({
  page,
}) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=200, h=100); Rect(x=500, y=100, w=200, h=100)");
  await selectInTree(page, "rect1", "rect2");
  const at = await screen(page, 200, 150);
  await page.keyboard.down("Control");
  await page.mouse.click(at.x, at.y);
  await page.keyboard.up("Control");
  await expect(elementRow(page, "rect1")).not.toHaveAttribute("data-selected", "true");
  await expect(elementRow(page, "rect2")).toHaveAttribute("data-selected", "true");
  await editor.stop();
});

test("a drawing asks whether the copy gets its own file; Share echoes the choice", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Drawing('sketch', open=False)");
  await selectInTree(page, "img1");
  await page.getByTestId("slide").focus();
  const echoesBefore = (await echoes(page)).length;

  await page.keyboard.press("Control+d");
  await expect(page.getByTestId("copy-drawings-question")).toBeVisible();
  await page.getByTestId("copy-drawings-cancel").click();
  await expect(page.getByTestId("copy-drawings-question")).toBeHidden();
  expect(await treeIds(page)).toEqual(["img1"]);
  expect((await echoes(page)).length).toBe(echoesBefore);

  await page.getByTestId("slide").focus();
  await page.keyboard.press("Control+d");
  await page.getByTestId("copy-drawings-share").click();
  await expect.poll(() => lastEcho(page)).toBe('img1.duplicate(drawings="share")');
  await expect.poll(() => treeIds(page)).toEqual(["img1", "img2"]);
  await editor.stop();
});
