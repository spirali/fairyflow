import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { launch, open, pixel, screen, tempProject } from "./support/editor";

const prompt = (page: Page) => page.getByTestId("console-prompt").locator(".cm-content");
const log = (page: Page) => page.getByTestId("console-log");
const panel = (page: Page) => page.getByTestId("markup-editor");
const text = (page: Page) => page.getByTestId("markup-text").locator(".cm-content");

async function run(page: Page, command: string) {
  await prompt(page).click();
  await page.keyboard.insertText(command);
  await page.keyboard.press("Shift+Enter");
  // A cell clears when it succeeds, and a second run is refused until then.
  await expect(prompt(page)).not.toContainText(command.split("\n")[0]);
}

async function start(page: Page, command: string) {
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, command);
  await expect(log(page)).toContainText("created 1 element");
}

async function doubleClick(page: Page, x: number, y: number) {
  const at = await screen(page, x, y);
  await page.mouse.dblclick(at.x, at.y);
}

async function replaceAll(page: Page, value: string) {
  await text(page).click();
  await page.keyboard.press("Control+A");
  await page.keyboard.insertText(value);
}

/** The number of slide samples along a row that differ from the background. */
async function inkAlong(page: Page, y: number): Promise<number> {
  let count = 0;
  for (let x = 100; x < 1200; x += 6) {
    const [r, g, b] = await pixel(page, x, y);
    if (r + g + b > 150) count += 1;
  }
  return count;
}

test("double-clicking text opens the editor and typing updates the canvas", async ({ page }) => {
  await start(page, 'Text("short", x=100, y=100)');
  await doubleClick(page, 130, 130);
  await expect(panel(page)).toBeVisible();
  await expect(text(page)).toHaveText("short");
  const before = await inkAlong(page, 130);
  await replaceAll(page, "a much longer line of text than before");
  await expect.poll(() => inkAlong(page, 130)).toBeGreaterThan(before);
});

test("double-clicking a shape opens no markup editor", async ({ page }) => {
  await start(page, "Rect(x=100, y=100, w=200, h=200)");
  await doubleClick(page, 150, 150);
  await expect(panel(page)).toHaveCount(0);
  // The Properties panel shows the shape's properties instead (feature 009).
  await expect(page.getByTestId("property-grid")).toBeVisible();
});

test("an error is underlined and the canvas keeps the last valid text", async ({ page }) => {
  await start(page, 'Text("valid text here", x=100, y=100)');
  await doubleClick(page, 130, 130);
  await expect(panel(page)).toBeVisible();
  const before = await inkAlong(page, 130);
  await replaceAll(page, "a < b");
  await expect(page.getByTestId("markup-error")).toContainText("<");
  await expect(panel(page).locator(".cm-markup-error")).toHaveCount(1);
  await expect.poll(() => inkAlong(page, 130)).toBe(before);
});

test("an edit is one undo step and echoes", async ({ page }) => {
  await start(page, 'Text("one", x=100, y=100)');
  await doubleClick(page, 120, 130);
  await text(page).click();
  await page.keyboard.press("End");
  await page.keyboard.type(" two");
  // Leaving the editor commits; it stays shown in the Text tab (feature 012).
  await prompt(page).click();
  await expect(panel(page)).not.toHaveAttribute("data-session", "open");
  await expect(log(page).locator('[data-kind="echo"]').last()).toHaveText(
    '# text1.markup = "one two"',
  );
  await run(page, "print(text1.markup)");
  await expect(log(page).locator('[data-kind="output"]').last()).toHaveText("one two");
  await run(page, "undo()");
  await run(page, "print(text1.markup)");
  await expect(log(page).locator('[data-kind="output"]').last()).toHaveText("one");
});

test("an invalid final state keeps the last valid source and says so", async ({ page }) => {
  await start(page, 'Text("good", x=100, y=100)');
  await doubleClick(page, 120, 130);
  await replaceAll(page, "good more");
  await page.keyboard.insertText(" <");
  await expect(page.getByTestId("markup-error")).toBeVisible();
  await page.getByTestId("slide").click({ position: { x: 5, y: 5 } });
  await expect(page.getByText("the last valid version was kept")).toBeVisible();
  await run(page, "print(text1.markup)");
  await expect(log(page).locator('[data-kind="output"]').last()).toHaveText("good more");
});

test("leaving the editor commits it", async ({ page }) => {
  await start(page, 'Text("one", x=100, y=100)');
  await doubleClick(page, 120, 130);
  await replaceAll(page, "changed");
  await prompt(page).click();
  await expect(panel(page)).not.toHaveAttribute("data-session", "open");
  await run(page, "print(text1.markup)");
  await expect(log(page).locator('[data-kind="output"]').last()).toHaveText("changed");
});

test("Ctrl+T wraps the selection in a tag with its name selected", async ({ page }) => {
  await start(page, 'Text("word", x=100, y=100)');
  await doubleClick(page, 120, 130);
  await text(page).click();
  await page.keyboard.press("Control+A");
  await page.keyboard.press("Control+t");
  await expect(text(page)).toHaveText("«tag1:word»");
  await expect(panel(page).locator(".cm-markup-tag")).toHaveCount(1);
  await page.keyboard.type("name");
  await expect(text(page)).toHaveText("«name:word»");
});

test("code opens with line numbers, and its language is one row of the Text tab", async ({ page }) => {
  await start(page, 'Code("fn main() {}\\nlet x = 1;", language="rust", x=100, y=100)');
  await doubleClick(page, 120, 120);
  await expect(panel(page)).toBeVisible();
  await expect(panel(page).locator(".cm-lineNumbers .cm-gutterElement").last()).toHaveText("2");
  // Feature 012: the language is shown once, as the Text tab's row, not in the editor too.
  await expect(page.getByTestId("language-select")).toHaveCount(0);
  await expect(page.getByTestId("field-language")).toHaveValue("rust");
});

test("the editor keeps its layout when it gets focus", async ({ page }) => {
  await start(page, 'Code("fn main() {}", language="rust", x=100, y=100)');
  await page.getByTestId("slide").click({ position: { x: 5, y: 5 } });
  await page.locator('[data-element-row="code1"]').click();
  const box = page.getByTestId("markup-text");
  const before = await box.boundingBox();
  await text(page).click();
  await expect(panel(page)).toHaveAttribute("data-session", "open");
  expect(await box.boundingBox()).toEqual(before);
  await expect(page.getByTestId("arrow-to-token")).toBeEnabled();
});
