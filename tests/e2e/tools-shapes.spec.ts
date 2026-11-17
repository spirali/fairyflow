import { expect } from "@playwright/test";
import { test } from "./support/test";
import { click, drag, elementRow, launch, open } from "./support/editor";
import { activeTool, chooseTool, isLocked, lastEcho } from "./support/tools";

test.use({ viewport: { width: 1600, height: 1000 } });

/** Drags with Shift held, as Shift-constrained drawing. */
async function shiftDrag(page: import("@playwright/test").Page, from: [number, number], to: [number, number]) {
  await page.keyboard.down("Shift");
  await drag(page, from, to);
  await page.keyboard.up("Shift");
}

test("ellipse and line: drag, Shift and click defaults, then back to select (US2)", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await chooseTool(page, "e");
  await shiftDrag(page, [100, 100], [400, 250]);
  await expect(elementRow(page, "ellipse1")).toBeVisible();
  await expect.poll(() => lastEcho(page)).toBe("Ellipse(x=100, y=100, w=300, h=300)");
  expect(await activeTool(page)).toBe("select");

  await chooseTool(page, "l");
  await drag(page, [600, 100], [900, 200]);
  await expect.poll(() => lastEcho(page)).toBe("Line(x=600, y=100, x2=900, y2=200)");
  await chooseTool(page, "l");
  await shiftDrag(page, [600, 400], [900, 690]);
  await expect.poll(() => lastEcho(page)).toMatch(/^Line\(x=600, y=400, /);
  const [, x2, y2] = (await lastEcho(page))!.match(/x2=([\d.]+), y2=([\d.]+)/)!.map(Number);
  // 45°: as far right as down.
  expect(x2 - 600).toBeCloseTo(y2 - 400, 1);

  await chooseTool(page, "r");
  await click(page, 1200, 700);
  await expect.poll(() => lastEcho(page)).toBe("Rect(x=1200, y=700, w=200, h=100)");
  expect(await activeTool(page)).toBe("select");
  await editor.stop();
});

test("arrow and path return to select; a locked rectangle stays until Escape", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await chooseTool(page, "a");
  await drag(page, [100, 600], [400, 700]);
  await expect(elementRow(page, "path1")).toBeVisible();
  await expect.poll(() => activeTool(page)).toBe("select");

  await chooseTool(page, "p");
  await click(page, 100, 100);
  await click(page, 300, 100);
  await click(page, 300, 300);
  await page.keyboard.press("Enter");
  await expect(elementRow(page, "path2")).toBeVisible();
  await expect.poll(() => activeTool(page)).toBe("select");

  await chooseTool(page, "r");
  await chooseTool(page, "r");
  expect(await isLocked(page, "rect")).toBe(true);
  await expect(page.getByTestId("lock-dot")).toBeVisible();
  for (const x of [600, 900, 1200]) await drag(page, [x, 400], [x + 200, 500]);
  await expect(elementRow(page, "rect3")).toBeVisible();
  expect(await activeTool(page)).toBe("rect");
  await page.keyboard.press("Escape");
  expect(await activeTool(page)).toBe("select");
  expect(await isLocked(page, "rect")).toBe(false);

  // Shift-click on a button locks too.
  await page.locator('[data-tool="ellipse"]').click({ modifiers: ["Shift"] });
  expect(await isLocked(page, "ellipse")).toBe(true);
  await editor.stop();
});
