import { type Page, expect, test } from "@playwright/test";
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

test("selection follows in both directions within 100 ms at 200 elements", async ({ page }) => {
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
  const field = page.getByLabel("Name");
  await field.fill("title");
  await field.press("Enter");
  await expect(elementRow(page, "rect1")).toContainText("title");
  await expect(elementRow(page, "rect1")).toContainText("rect1");
  await expect.poll(() => tryReadScene(editor.project, "scene-1")?.elements[0]?.name).toBe("title");
  await editor.stop();
});

test("a name already in use is refused with a reason", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [100, 100], [300, 300]);
  await drag(page, [500, 100], [700, 300]);
  await elementRow(page, "rect2").dblclick();
  const field = page.getByLabel("Name");
  await field.fill("rect1");
  await field.press("Enter");
  await expect(page.getByRole("status")).toContainText("already used");
  await expect(elementRow(page, "rect2")).not.toContainText("rect1");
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
