import { expect } from "@playwright/test";
import { test } from "./support/test";
import { click, drag, elementRow, launch, open } from "./support/editor";
import { activeTool, chooseTool, isLocked, lastEcho, undoCount } from "./support/tools";

test.use({ viewport: { width: 1600, height: 1000 } });

const editorText = (page: import("@playwright/test").Page) =>
  page.getByTestId("markup-text").locator(".cm-content");

/** Types into the markup editor once it has focus (keys before that are tool shortcuts). */
async function typeText(page: import("@playwright/test").Page, text: string) {
  await expect(editorText(page)).toBeFocused();
  await page.keyboard.type(text);
}

test("text tool: caret, live typing, one step and one echo on Escape (US1)", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await chooseTool(page, "t");
  await click(page, 120, 80);
  await expect(page.getByTestId("text-caret")).toHaveCount(1);
  await expect(page.getByTestId("markup-pending")).toHaveText("new text");
  await expect(editorText(page)).toBeFocused();
  await typeText(page, "Hello");
  await expect(page.getByTestId("text-caret")).toHaveCount(0);
  await expect(elementRow(page, "text1")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(elementRow(page, "text1")).toBeVisible();
  await expect.poll(() => lastEcho(page)).toBe('Text("Hello", x=120, y=80)');
  expect(await activeTool(page)).toBe("select");
  expect(await undoCount(page)).toBe(1);
  await editor.stop();
});

test("leaving without typing, or after deleting everything, creates nothing", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await chooseTool(page, "t");
  await click(page, 120, 80);
  await page.keyboard.press("Escape");
  // Escape also leaves the tool (FR-008).
  expect(await activeTool(page)).toBe("select");
  await chooseTool(page, "t");
  await click(page, 300, 300);
  await typeText(page, "ab");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  // Clicking outside the slide leaves the editor.
  await page.getByTestId("console-log").click();
  await expect(page.getByTestId("markup-editor")).toHaveCount(0);
  await expect(page.locator("[data-element-row]")).toHaveCount(0);
  expect(await undoCount(page)).toBe(0);
  await editor.stop();
});

test("code tool, text tool on existing text, and a locked text tool", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await chooseTool(page, "c");
  await drag(page, [400, 400], [700, 600]);
  await expect(page.getByTestId("markup-pending")).toHaveText("new code");
  await typeText(page, "x = 1");
  await page.keyboard.press("Escape");
  await expect.poll(() => lastEcho(page)).toBe('Code("x = 1", x=400, y=400)');

  await chooseTool(page, "t");
  await click(page, 120, 80);
  await typeText(page, "Title");
  await page.keyboard.press("Escape");
  await chooseTool(page, "t");
  await click(page, 140, 100);
  await expect(page.getByTestId("markup-editor")).toBeVisible();
  await expect(page.getByTestId("markup-pending")).toHaveCount(0);
  await page.keyboard.press("Escape");

  // Locked: a click elsewhere on the slide commits and starts the next text.
  await chooseTool(page, "t");
  await chooseTool(page, "t");
  expect(await isLocked(page, "text")).toBe(true);
  await click(page, 120, 300);
  await typeText(page, "One");
  await click(page, 120, 500);
  await typeText(page, "Two");
  expect(await activeTool(page)).toBe("text");
  await expect(elementRow(page, "text2")).toBeVisible();
  // Escape commits the last one and releases the lock (FR-003a).
  await page.keyboard.press("Escape");
  await expect(elementRow(page, "text3")).toBeVisible();
  expect(await activeTool(page)).toBe("select");
  await editor.stop();
});
