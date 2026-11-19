import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { click, drag, elementRow, launch, open, overlay } from "./support/editor";

const prompt = (page: Page) => page.getByTestId("console-prompt").locator(".cm-content");
const log = (page: Page) => page.getByTestId("console-log");
const slideCursor = (page: Page) =>
  page.getByTestId("slide").evaluate((node) => getComputedStyle(node).cursor);
const promptHasFocus = (page: Page) =>
  page.evaluate(
    () => !!document.activeElement?.closest("[data-testid=console-prompt]"),
  );

async function makeRects(page: Page) {
  await prompt(page).click();
  await page.keyboard.insertText("for i in range(3): Rect(x=100 + i * 800, y=100, w=100, h=100)");
  await page.keyboard.press("Shift+Enter");
  await expect(log(page)).toContainText("created 3 elements");
}

async function typeInPrompt(page: Page, text: string) {
  await prompt(page).click();
  await page.keyboard.type(text);
}

test("a plain click selects and leaves the prompt text alone", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await typeInPrompt(page, "x = ");
  await click(page, 150, 150);
  await expect(overlay(page, "rect1")).toHaveCount(1);
  await expect(prompt(page)).toHaveText("x = ");
  expect(await promptHasFocus(page)).toBe(false);
  await page.keyboard.press("Delete");
  await expect(elementRow(page, "rect1")).toHaveCount(0);
  await expect(prompt(page)).toHaveText("x = ");
  await editor.stop();
});

test("a plain drag moves the element while the prompt has text", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await typeInPrompt(page, "x = ");
  await drag(page, [150, 150], [250, 200]);
  await expect(log(page)).toContainText("# rect1.move(100, 50)");
  await editor.stop();
});

test("Ctrl+click inserts the name, keeps focus and selection, with text or empty", async ({
  page,
}) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await typeInPrompt(page, "x = ");
  await click(page, 150, 150, ["Control"]);
  await expect(prompt(page)).toHaveText("x = rect1");
  expect(await promptHasFocus(page)).toBe(true);
  await expect(overlay(page, "rect1")).toHaveCount(0);

  await page.keyboard.press("Control+a");
  await page.keyboard.press("Delete");
  await click(page, 950, 150, ["Control"]);
  await expect(prompt(page)).toHaveText("rect2");
  expect(await promptHasFocus(page)).toBe(true);
  await editor.stop();
});

test("Ctrl+click on the empty slide inserts nothing", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await typeInPrompt(page, "x = ");
  await click(page, 600, 800, ["Control"]);
  await expect(prompt(page)).toHaveText("x = ");
  expect(await promptHasFocus(page)).toBe(true);
  await editor.stop();
});

test("Ctrl shows a crosshair over the slide while the prompt has focus", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await typeInPrompt(page, "x = ");
  expect(await slideCursor(page)).not.toBe("crosshair");
  await page.keyboard.down("Control");
  await expect.poll(() => slideCursor(page)).toBe("crosshair");
  await page.keyboard.up("Control");
  await expect.poll(() => slideCursor(page)).not.toBe("crosshair");

  await page.keyboard.down("Control");
  await expect.poll(() => slideCursor(page)).toBe("crosshair");
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await expect.poll(() => slideCursor(page)).not.toBe("crosshair");
  await page.keyboard.up("Control");
  await editor.stop();
});

test("with the prompt unfocused, Ctrl gives no crosshair and Ctrl+click extends", async ({
  page,
}) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await click(page, 150, 150);
  await page.keyboard.down("Control");
  expect(await slideCursor(page)).not.toBe("crosshair");
  await page.keyboard.up("Control");
  await click(page, 950, 150, ["Control"]);
  await expect(overlay(page, "rect1")).toHaveCount(1);
  await expect(overlay(page, "rect2")).toHaveCount(1);
  await editor.stop();
});
