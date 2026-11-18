import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { elementRow, launch, open } from "./support/editor";
import { run, selectInTree, undo, value } from "./support/panel";
import { echoes, lastEcho } from "./support/tools";

// Feature 016, US3: dragging rows in the element tree.

async function treeIds(page: Page): Promise<(string | null)[]> {
  return page
    .locator("[data-element-row]")
    .evaluateAll((rows) => rows.map((row) => row.getAttribute("data-element-row")));
}

type Where = "above" | "onto" | "below";

/**
 * Drags one row to another: onto its upper edge, its middle or its lower edge, at the left edge so
 * a drop between rows of different depth lands at the shallower one. The tree takes the pointer's
 * position a frame late, so the pointer moves a little at the target before it is released.
 */
async function dragRow(page: Page, from: string, to: string, where: Where, options: { release?: boolean } = {}) {
  const { release = true } = options;
  const source = (await elementRow(page, from).boundingBox())!;
  const target = (await elementRow(page, to).boundingBox())!;
  const y = target.y + (where === "above" ? 3 : where === "below" ? target.height - 3 : target.height / 2);
  await page.mouse.move(source.x + 40, source.y + source.height / 2);
  await page.mouse.down();
  await page.mouse.move(source.x + 40, source.y + source.height / 2 + 6, { steps: 3 });
  await page.mouse.move(target.x + 4, y, { steps: 8 });
  await page.mouse.move(target.x + 5, y, { steps: 2 });
  await page.mouse.move(target.x + 4, y, { steps: 2 });
  if (release) await page.mouse.up();
}

const THREE = "Rect(x=100, y=100, w=100, h=50); Rect(x=100, y=200, w=100, h=50); Rect(x=100, y=300, w=100, h=50)";

test("a row dropped between two others moves there, echoes it, and undoes in one step", async ({
  page,
}) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, THREE);
  await dragRow(page, "rect3", "rect1", "above");
  await expect.poll(() => treeIds(page)).toEqual(["rect3", "rect1", "rect2"]);
  await expect.poll(() => lastEcho(page)).toBe("scene.add(rect3, 0)");
  await undo(page);
  await expect.poll(() => treeIds(page)).toEqual(["rect1", "rect2", "rect3"]);
  await editor.stop();
});

test("dropping onto a column appends to it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Column(Rect(w=100, h=40), Rect(w=100, h=40), x=200, y=200); Rect(x=900, y=100, w=100, h=50)");
  await dragRow(page, "rect3", "column1", "onto");
  await expect.poll(() => lastEcho(page)).toBe("column1.add(rect3, 2)");
  await expect(await value(page, "len(column1.children)")).toHaveText("3");
  await editor.stop();
});

test("an element dragged out of a group keeps its place on the slide", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Group(Rect(x=300, y=300, w=100, h=50), Rect(x=600, y=300, w=80, h=50)); Rect(x=100, y=100, w=50, h=50)");
  const before = await (await value(page, "(rect2.x, rect2.y, rect2.w, rect2.h)")).textContent();
  await dragRow(page, "rect2", "rect3", "above");
  await expect.poll(() => lastEcho(page)).toBe("scene.add(rect2, 1)");
  await expect.poll(() => treeIds(page)).toEqual(["group1", "rect1", "rect2", "rect3"]);
  await expect(await value(page, "(rect2.x, rect2.y, rect2.w, rect2.h)")).toHaveText(before!);
  await editor.stop();
});

test("selected rows move together and keep their order", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, `${THREE}; Rect(x=100, y=400, w=100, h=50)`);
  await selectInTree(page, "rect1", "rect2");
  await dragRow(page, "rect1", "rect4", "below");
  await expect.poll(() => treeIds(page)).toEqual(["rect3", "rect4", "rect1", "rect2"]);
  await editor.stop();
});

test("a group cannot be dropped onto its own child", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Group(Rect(x=300, y=300, w=100, h=50), Rect(x=600, y=300, w=80, h=50))");
  const echoed = (await echoes(page)).length;
  await dragRow(page, "group1", "rect1", "above");
  // Messages are handled in order, so once this answers, the earlier ones have been.
  await value(page, "1");
  expect((await echoes(page)).length).toBe(echoed);
  await expect.poll(() => treeIds(page)).toEqual(["group1", "rect1", "rect2"]);
  await editor.stop();
});

test("Esc during a drag changes nothing", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, THREE);
  const echoed = (await echoes(page)).length;
  await dragRow(page, "rect3", "rect1", "above", { release: false });
  await page.keyboard.press("Escape");
  await page.mouse.up();
  // Messages are handled in order, so once this answers, the earlier ones have been.
  await value(page, "1");
  expect((await echoes(page)).length).toBe(echoed);
  await expect.poll(() => treeIds(page)).toEqual(["rect1", "rect2", "rect3"]);
  await editor.stop();
});
