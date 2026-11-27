import { rmSync } from "node:fs";
import { join } from "node:path";
import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import {
  click,
  drag,
  elementRow,
  launch,
  open,
  overlay,
  project200,
  tryReadScene,
  screen,
} from "./support/editor";
import { BLUE, projectWithPng, saveLikeAnEditor, solidPng } from "./support/files";
import { run, start } from "./support/timeline";

/** Starts a timer at the next pointer press, stopped when `selector` exists. */
function armSelectionTimer(page: Page, selector: string): Promise<void> {
  return page.evaluate((target) => {
    const state = window as unknown as { selectionMs?: number };
    delete state.selectionMs;
    document.addEventListener(
      "pointerdown",
      () => {
        const start = performance.now();
        const check = () => {
          if (document.querySelector(target)) {
            state.selectionMs = performance.now() - start;
            observer.disconnect();
          }
        };
        const observer = new MutationObserver(check);
        observer.observe(document.body, {
          subtree: true,
          childList: true,
          attributes: true,
        });
        check();
      },
      { capture: true, once: true },
    );
  }, selector);
}

async function selectionMs(page: Page): Promise<number> {
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { selectionMs?: number }).selectionMs))
    .toBeDefined();
  return page.evaluate(() => (window as unknown as { selectionMs: number }).selectionMs);
}

test("each element appears in stored order with its type and ID", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await page.keyboard.press("r"); // again: locked for several rectangles
  await drag(page, [100, 100], [300, 300]);
  await drag(page, [500, 100], [700, 300]);
  await expect
    .poll(() =>
      page
        .locator("[data-element-row]")
        .evaluateAll((all) => all.map((row) => row.getAttribute("data-element-row"))),
    )
    .toEqual(["rect1", "rect2"]);
  await expect(elementRow(page, "rect1").locator("svg")).toHaveCount(1);
  await editor.stop();
});

test("selection follows in both directions within 100 ms at 200 elements", { tag: "@timing" }, async ({ page }) => {
  const editor = await launch(project200());
  await open(page, editor);

  await armSelectionTimer(page, '[data-element-row="rect3"][data-selected]');
  const fromCanvas = await screen(page, 40 + 2 * 92 + 40, 80);
  await page.mouse.click(fromCanvas.x, fromCanvas.y);
  expect(await selectionMs(page)).toBeLessThan(100);

  await armSelectionTimer(page, '[data-testid=selection-overlay] rect[data-element="rect5"]');
  await elementRow(page, "rect5").click();
  expect(await selectionMs(page)).toBeLessThan(100);
  await editor.stop();
});

test("a selection made on the canvas scrolls into view in the tree", async ({ page }) => {
  const editor = await launch(project200());
  await open(page, editor);
  await click(page, 40 + 19 * 92 + 40, 40 + 9 * 100 + 40);
  await expect(elementRow(page, "rect200")).toBeVisible();
  await expect(elementRow(page, "rect200")).toHaveAttribute("data-selected", "true");
  await editor.stop();
});

test("renaming keeps the automatic ID visible", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [100, 100], [300, 300]);
  await elementRow(page, "rect1").click();
  await page.keyboard.press("F2");
  const field = page.getByLabel("Name", { exact: true });
  await field.fill("title");
  await field.press("Enter");
  await expect(elementRow(page, "rect1")).toContainText("title");
  await expect(elementRow(page, "rect1")).toContainText("rect1");
  await expect.poll(() => tryReadScene(editor.project, "scene-1")?.elements[0]?.name).toBe("title");
  await editor.stop();
});

async function twoRects(page: Page) {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await page.keyboard.press("r"); // again: locked for several rectangles
  await drag(page, [100, 100], [300, 300]);
  await drag(page, [500, 100], [700, 300]);
  // Only a name somebody chose can be taken; an element without one is reached by its ID.
  await elementRow(page, "rect1").dblclick();
  await page.getByLabel("Name", { exact: true }).fill("first");
  await page.keyboard.press("Enter");
  await elementRow(page, "rect2").dblclick();
  const field = page.getByLabel("Name", { exact: true });
  await field.fill("first");
  await field.press("Enter");
  return { editor, field };
}

test("a name already in use is refused next to its row", async ({ page }) => {
  const { editor, field } = await twoRects(page);
  const error = page.getByTestId("rename-error");
  await expect(error).toContainText("already used");
  await expect(page.getByRole("status")).toHaveCount(0);
  const row = (await elementRow(page, "rect2").boundingBox())!;
  const shown = (await error.boundingBox())!;
  expect(shown.y).toBeGreaterThanOrEqual(row.y);
  expect(shown.y).toBeLessThan(row.y + row.height + 12);
  expect(shown.x).toBeLessThan(row.x + row.width);
  await expect(field).toBeFocused();
  await expect(field).toHaveValue("first");
  await editor.stop();
});

test("a refused name can be corrected in place", async ({ page }) => {
  const { editor, field } = await twoRects(page);
  await expect(page.getByTestId("rename-error")).toBeVisible();
  await page.keyboard.insertText("title");
  await expect(page.getByTestId("rename-error")).toHaveCount(0);
  await field.press("Enter");
  await expect(elementRow(page, "rect2")).toContainText("title");
  await expect(page.getByTestId("rename-error")).toHaveCount(0);
  await editor.stop();
});

test("Escape leaves a refused rename with the old name", async ({ page }) => {
  const { editor, field } = await twoRects(page);
  await expect(page.getByTestId("rename-error")).toBeVisible();
  await field.press("Escape");
  await expect(page.getByTestId("rename-error")).toHaveCount(0);
  await expect(page.getByLabel("Name", { exact: true })).toHaveCount(0);
  await expect(elementRow(page, "rect2")).toContainText("rect2");
  await editor.stop();
});

test("Delete with the tree focused removes the selection", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [100, 100], [300, 300]);
  await elementRow(page, "rect1").click();
  await expect(overlay(page, "rect1")).toHaveCount(1);
  await page.keyboard.press("Delete");
  await expect(elementRow(page, "rect1")).toHaveCount(0);
  await editor.stop();
});

test("each row shows its element's colors, and names stay aligned", async ({ page }) => {
  const editor = await start(page);
  await run(
    page,
    'Rect(x=100, y=100, fill="#3fa34d", stroke="#222222", stroke_width=2)\n' +
      'Line(x=100, y=300, stroke="#ff0000", stroke_width=3)\n' +
      't = Text("hi")\nt.color = "#33aa55"\nGroup(Ellipse(), w=300, h=200)\n' +
      'Rect(x=500, y=100, stroke="#222222", stroke_width=2, dash=[12, 6])',
  );
  const swatch = (id: string) => elementRow(page, id).getByTestId("swatch");
  await expect(swatch("rect1")).toHaveAttribute("data-swatch-fill", "#3fa34d");
  await expect(swatch("rect1")).toHaveAttribute("data-swatch-stroke", "#222222");
  await expect(swatch("rect1")).toHaveAttribute("title", "fill #3fa34d · stroke #222222 2px");
  await expect(swatch("rect1")).not.toHaveAttribute("data-swatch-dashed");
  await expect(swatch("rect2")).toHaveAttribute("data-swatch-dashed", "true");
  await expect(swatch("rect2")).toHaveAttribute("title", /2px dashed 12 6$/);
  await expect(swatch("path1")).toHaveAttribute("data-swatch-fill", "");
  await expect(swatch("path1")).toHaveAttribute("data-swatch-stroke", "#ff0000");
  await expect(swatch("text1")).toHaveAttribute("data-swatch-fill", "#33aa55");
  await expect(elementRow(page, "group1")).toBeVisible();
  await expect(swatch("group1")).toHaveCount(0);
  const nameLeft = async (id: string) =>
    (await elementRow(page, id).locator("[data-element-name]").boundingBox())!.x;
  expect(await nameLeft("group1")).toBe(await nameLeft("rect1"));
  await editor.stop();
});

test("an image's row shows its file as a thumbnail, renewed when the file changes", async ({
  page,
}) => {
  const root = projectWithPng();
  saveLikeAnEditor(
    join(root, "assets/b.svg"),
    Buffer.from(
      '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">' +
        '<circle cx="20" cy="10" r="8" fill="green"/></svg>',
    ),
  );
  const editor = await launch(root);
  await open(page, editor);
  await run(page, 'Image("assets/a.png", x=100, y=100)\nImage("assets/b.svg", x=500, y=100)');
  const swatch = (id: string) => elementRow(page, id).getByTestId("swatch");
  await expect(swatch("img1")).toHaveAttribute("data-thumbnail", "true");
  await expect(swatch("img2")).toHaveAttribute("data-thumbnail", "true");
  const red = (await swatch("img1").getAttribute("src"))!;

  saveLikeAnEditor(join(root, "assets/a.png"), solidPng(32, 32, BLUE));
  await expect(swatch("img1")).not.toHaveAttribute("src", red);

  rmSync(join(root, "assets/a.png"));
  // A missing file is given a few seconds to come back before it counts as unreadable.
  await expect(elementRow(page, "img1").locator("[data-file-problem]")).toHaveAttribute(
    "title",
    /a\.png cannot be found/,
    { timeout: 10_000 },
  );
  await expect(elementRow(page, "img1").locator("[data-thumbnail]")).toHaveCount(0);
  await editor.stop();
});
