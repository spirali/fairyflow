import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { screen } from "./support/editor";
import { run, start, value } from "./support/panel";

// Feature 015, US6: selecting elements with a box dragged from empty canvas.

async function boxDrag(page: Page, from: [number, number], to: [number, number], keys: string[] = []) {
  const a = await screen(page, ...from);
  const b = await screen(page, ...to);
  for (const key of keys) await page.keyboard.down(key);
  await page.mouse.move(a.x, a.y);
  await page.mouse.down();
  await page.mouse.move((a.x + b.x) / 2, (a.y + b.y) / 2, { steps: 4 });
  await page.mouse.move(b.x, b.y, { steps: 4 });
  if (keys.length === 0) await expect(page.locator("[data-marquee]")).toBeVisible();
  await page.mouse.up();
  for (const key of keys) await page.keyboard.up(key);
}

async function selected(page: Page): Promise<string> {
  return (await (await value(page, "sorted(e.id for e in sel)")).textContent()) ?? "";
}

test("a box selects what it touches, Alt only what it encloses, Shift adds", async ({ page }) => {
  await start(page);
  await run(page, "Rect(x=100, y=100, w=100, h=100)\nRect(x=300, y=100, w=100, h=100)\nRect(x=500, y=100, w=100, h=100)");
  await run(page, "Collection([]).select()");

  await boxDrag(page, [50, 50], [350, 250]);
  await expect.poll(() => selected(page)).toBe("['rect1', 'rect2']");

  await run(page, "Collection([]).select()");
  await boxDrag(page, [50, 50], [350, 250], ["Alt"]);
  await expect.poll(() => selected(page)).toBe("['rect1']");

  await boxDrag(page, [450, 50], [650, 250], ["Shift"]);
  await expect.poll(() => selected(page)).toBe("['rect1', 'rect3']");
});
