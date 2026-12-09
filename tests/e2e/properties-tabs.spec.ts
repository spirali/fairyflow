import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { screen } from "./support/editor";
import { echoCount, run, selectInTree, showTab, start, undo, value } from "./support/panel";

// Feature 012, User Story 2: the Properties panel's tabs and editing text without a double-click
// (quickstart §3).

const panel = (page: Page) => page.getByTestId("properties-panel");
const tabs = (page: Page) => page.getByTestId("panel-tabs").locator("[data-tab]");

async function clickSlide(page: Page, x: number, y: number, count = 1) {
  const at = await screen(page, x, y);
  await page.mouse.click(at.x, at.y, { clickCount: count });
}

test("one click on a text shows its source in the Text tab, and typing edits it", async ({ page }) => {
  const editor = await start(page);
  await run(page, 'Text("<text size=\'64\'>Hello</text>", x=200, y=200)');
  await run(page, "Rect(x=900, y=600)");
  await clickSlide(page, 260, 240);
  await expect(panel(page)).toHaveAttribute("data-tab", "text");
  // The editor shows the source at once, without a session yet.
  const editorBox = page.getByTestId("markup-editor");
  const text = editorBox.locator(".cm-content");
  await expect(text).toContainText("Hello");
  await expect(editorBox).not.toHaveAttribute("data-session", "open");

  // Keys typed while the canvas has focus stay shortcuts: R picks the rectangle tool.
  await page.keyboard.press("r");
  await expect(page.getByTitle("Rectangle (R)")).toHaveAttribute("aria-pressed", "true");
  await expect(text).toHaveText("<text size='64'>Hello</text>");
  await page.keyboard.press("v");

  const before = await echoCount(page);
  await text.click();
  await expect(text).toBeFocused();
  await expect(editorBox).toHaveAttribute("data-session", "open");
  await text.press("Control+End");
  await page.keyboard.type("!");
  // The canvas follows as the author types: the element grows.
  await expect
    .poll(async () => Number(await (await value(page, "text1.w")).textContent()))
    .toBeGreaterThan(0);

  // Leaving the editor commits the whole edit as one step.
  await showTab(page, "position");
  await expect.poll(() => echoCount(page)).toBe(before + 1);
  await expect(await value(page, "'!' in text1.markup")).toHaveText("True");
  await undo(page);
  await expect(await value(page, "'!' in text1.markup")).toHaveText("False");
  await editor.stop();
});

test("the open tab stays from one text to another, and a rectangle has no Text tab", async ({
  page,
}) => {
  const editor = await start(page);
  await run(page, 'Text("One", x=100, y=100)\nText("Two", x=100, y=400)\nRect(x=900, y=600)');
  await selectInTree(page, "text1");
  await showTab(page, "lifetime");
  await selectInTree(page, "text2");
  await expect(panel(page)).toHaveAttribute("data-tab", "lifetime");
  await selectInTree(page, "rect1");
  await expect(tabs(page)).toHaveText(["Position", "Style", "Lifetime"]);
  await expect(page.getByTestId("panel-tabs").locator('[data-tab="text"]')).toHaveCount(0);
  await editor.stop();
});

test("a text selected after a rectangle keeps the open Lifetime tab", async ({ page }) => {
  const editor = await start(page);
  await run(page, 'Text("One", x=100, y=100)\nRect(x=900, y=600)');
  await selectInTree(page, "rect1");
  await showTab(page, "lifetime");
  await selectInTree(page, "text1");
  await expect(panel(page)).toHaveAttribute("data-tab", "lifetime");
  await editor.stop();
});

test("the chosen tab comes back after nothing was selected", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Rect(x=100, y=100)\nRect(x=900, y=600)");
  await selectInTree(page, "rect1");
  await showTab(page, "style");
  await clickSlide(page, 1700, 200);
  await expect(page.getByTestId("panel-header")).toHaveCount(0);
  await selectInTree(page, "rect2");
  await expect(panel(page)).toHaveAttribute("data-tab", "style");
  await editor.stop();
});

test("a text selected after nothing keeps the tab chosen on a text", async ({ page }) => {
  const editor = await start(page);
  await run(page, 'Text("One", x=100, y=100)\nText("Two", x=100, y=400)');
  await selectInTree(page, "text1");
  await showTab(page, "style");
  await clickSlide(page, 1700, 200);
  await expect(page.getByTestId("panel-header")).toHaveCount(0);
  await selectInTree(page, "text2");
  await expect(panel(page)).toHaveAttribute("data-tab", "style");
  // The same element again, too.
  await clickSlide(page, 1700, 200);
  await expect(page.getByTestId("panel-header")).toHaveCount(0);
  await selectInTree(page, "text2");
  await expect(panel(page)).toHaveAttribute("data-tab", "style");
  await editor.stop();
});

test("a double-click on a code element opens its Text tab with the editor focused", async ({
  page,
}) => {
  const editor = await start(page);
  await run(page, 'Code("value = 42", "python", x=600, y=400, size=48)');
  await run(page, "Rect(x=100, y=100)");
  await selectInTree(page, "rect1");
  await clickSlide(page, 620, 420, 2);
  await expect(panel(page)).toHaveAttribute("data-tab", "text");
  await expect(page.getByTestId("markup-editor").locator(".cm-content")).toBeFocused();
  await editor.stop();
});
