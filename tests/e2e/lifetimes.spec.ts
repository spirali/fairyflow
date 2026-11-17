import { expect } from "@playwright/test";
import { test } from "./support/test";
import { click, elementRow, overlay } from "./support/editor";
import { focusCanvas, log, run, start, thumb, value } from "./support/timeline";

async function fourSegments(page: import("@playwright/test").Page) {
  await start(page);
  await run(page, 'cue()\ncue()\ncue()\nr = Rect(x=100, y=100, w=200, h=200)\nplayhead.go(1)');
  await expect(elementRow(page, "rect1")).toBeVisible();
}

test("a dead element is marked in the tree and can be selected there", async ({ page }) => {
  await fourSegments(page);
  await run(page, "r.born = 2");
  await expect(elementRow(page, "rect1")).toHaveAttribute("data-alive", "false");
  await elementRow(page, "rect1").click();
  await expect(elementRow(page, "rect1")).toHaveAttribute("data-selected", "true");
  await expect(overlay(page, "rect1")).toHaveCount(0);
  await thumb(page, 1).click();
  await expect(elementRow(page, "rect1")).toHaveAttribute("data-alive", "true");
});

test("dragging a bar handle moves a birth, as one undo step with an echo", async ({ page }) => {
  await fourSegments(page);
  await click(page, 150, 150);
  const bar = page.locator('[data-lifetime="rect1"]');
  const handle = bar.locator('[data-lifetime-handle="from"]');
  const box = (await bar.boundingBox())!;
  const start = (await handle.boundingBox())!;
  await page.mouse.move(start.x + 1, start.y + 6);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * (1.5 / 8), box.y + box.height / 2, { steps: 4 });
  await page.mouse.up();
  await expect(log(page).locator('[data-kind="echo"]').last()).toHaveText("# rect1.born = 2");
  await expect(await value(page, "r.born")).toHaveText("2");
  await run(page, "undo()");
  await expect(await value(page, "r.born")).toHaveText("None");
});

test("B makes the selection born here with a fade, and Shift+B without", async ({ page }) => {
  await fourSegments(page);
  await run(page, "playhead.go(2)");
  await elementRow(page, "rect1").click();
  await focusCanvas(page);
  await elementRow(page, "rect1").click();
  await page.keyboard.press("b");
  await expect(log(page).locator('[data-kind="echo"]').last()).toHaveText("# rect1.born_here()");
  await expect(await value(page, "len(r.keys('opacity'))")).toHaveText("2");
  await run(page, "undo()");
  await elementRow(page, "rect1").click();
  await page.keyboard.press("Shift+B");
  await expect(log(page).locator('[data-kind="echo"]').last()).toHaveText(
    "# rect1.born_here(fade=None)",
  );
  await expect(await value(page, "r.born")).toHaveText("2");
  await expect(await value(page, "len(r.keys('opacity'))")).toHaveText("0");
});
