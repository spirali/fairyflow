import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { launch, open, sceneRow } from "./support/editor";
import { run, selectInTree, undo, value } from "./support/panel";
import { lastEcho } from "./support/tools";

// Feature 016, US2: Ctrl+C, Ctrl+X and Ctrl+V.

async function treeIds(page: Page): Promise<(string | null)[]> {
  return page
    .locator("[data-element-row]")
    .evaluateAll((rows) => rows.map((row) => row.getAttribute("data-element-row")));
}

async function focusCanvas(page: Page) {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.getByTestId("slide").focus();
}

test("a box and its arrow are pasted into another scene, still attached to each other", async ({
  page,
}) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "box = Rect(x=100, y=100, w=200, h=100); a = Arrow((100, 500), (300, 150)); a.end = box.ref.right_center");
  await selectInTree(page, "rect1", "path1");
  await focusCanvas(page);
  await page.keyboard.press("Control+c");
  await run(page, "project.add_scene('two').open()");
  await expect(sceneRow(page, "two")).toHaveAttribute("data-current", "true");
  await expect.poll(() => treeIds(page)).toEqual([]);

  await focusCanvas(page);
  await page.keyboard.press("Control+v");
  await expect.poll(() => lastEcho(page)).toBe("paste()");
  await expect.poll(() => treeIds(page)).toEqual(["rect1", "path1"]);
  // The pasted arrow follows the pasted box.
  await run(page, "rect1.move(0, 300)");
  await expect(await value(page, "round(path1.end.x - rect1.right)")).toHaveText("0");
  await expect(await value(page, "round(path1.end.y - rect1.center_y)")).toHaveText("0");

  // One undo removes the paste, and the move before it is its own step.
  await undo(page);
  await undo(page);
  await expect.poll(() => treeIds(page)).toEqual([]);
  await editor.stop();
});

test("cut and paste bring an element back as a copy", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=200, h=100); Rect(x=500, y=100, w=50, h=50)");
  await selectInTree(page, "rect1");
  await focusCanvas(page);
  await page.keyboard.press("Control+x");
  await expect.poll(() => lastEcho(page)).toBe("rect1.cut()");
  await expect.poll(() => treeIds(page)).toEqual(["rect2"]);
  await page.keyboard.press("Control+v");
  await expect.poll(() => lastEcho(page)).toBe("paste()");
  await expect.poll(() => treeIds(page)).toEqual(["rect2", "rect3"]);
  await editor.stop();
});

test("Ctrl+V with a column selected pastes into it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=900, y=100, w=100, h=60); Column(Rect(w=100, h=40), x=200, y=200)");
  await selectInTree(page, "rect1");
  await focusCanvas(page);
  await page.keyboard.press("Control+c");
  await selectInTree(page, "column1");
  await focusCanvas(page);
  await page.keyboard.press("Control+v");
  await expect(await value(page, "len(column1.children)")).toHaveText("2");
  await editor.stop();
});

test("Ctrl+C in the console prompt copies text, not elements", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=200, h=100)");
  await selectInTree(page, "rect1");
  await page.getByTestId("console-prompt").locator(".cm-content").click();
  await page.keyboard.insertText("1 + 1");
  await page.keyboard.press("Control+a");
  await page.keyboard.press("Control+c");
  await focusCanvas(page);
  await page.keyboard.press("Control+v");
  // The prompt still holds the text typed above; clear it so the barrier command can run.
  await page.getByTestId("console-prompt").locator(".cm-content").click();
  await page.keyboard.press("Control+a");
  await page.keyboard.press("Delete");
  // Messages are handled in order, so once this answers, the earlier ones have been.
  await value(page, "1");
  expect(await treeIds(page)).toEqual(["rect1"]);
  await editor.stop();
});

test("a paste that had to drop a keyframe says so", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "r = Rect(x=100, y=100, w=200, h=100); cue(); r.key(x=100, at=0, segment=2); r.key(x=400, at=1, segment=2)");
  await run(page, "project.add_scene('two')");
  await selectInTree(page, "rect1");
  await focusCanvas(page);
  await page.keyboard.press("Control+c");
  await run(page, "project.scenes['two'].open()");
  await focusCanvas(page);
  await page.keyboard.press("Control+v");
  await expect(page.getByRole("status").filter({ hasText: "dropped (scene has fewer segments)" })).toBeVisible();
  await editor.stop();
});
