import { expect } from "@playwright/test";
import { test } from "./support/test";
import { click, elementRow, launch, open } from "./support/editor";
import { chooseTool, lastEcho, undoCount } from "./support/tools";

test.use({ viewport: { width: 1600, height: 1000 } });

test("math tool: typing, an underlined error, the fix and one echo (feature 031)", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await chooseTool(page, "m");
  await click(page, 120, 80);
  await expect(page.getByTestId("markup-pending")).toHaveText("Math");
  const text = page.getByTestId("markup-text").locator(".cm-content");
  await expect(text).toBeFocused();
  await page.keyboard.type("x^2");
  await expect(page.getByTestId("markup-error")).toHaveCount(0);

  await page.keyboard.type(" + foo(");
  await expect(page.getByTestId("markup-error")).toContainText("line 1, column");
  await expect(page.getByTestId("markup-text").locator(".cm-markup-error")).toBeVisible();

  await page.keyboard.type("3)");
  await expect(page.getByTestId("markup-error")).toHaveText("line 1, column 7: unknown variable: foo");

  for (let i = 0; i < " + foo(3)".length; i += 1) await page.keyboard.press("Backspace");
  await expect(page.getByTestId("markup-error")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(elementRow(page, "math1")).toBeVisible();
  await expect.poll(() => lastEcho(page)).toBe('Math("x^2", x=120, y=80)');
  expect(await undoCount(page)).toBe(1);
  await editor.stop();
});
