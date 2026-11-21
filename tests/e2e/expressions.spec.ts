import { expect } from "@playwright/test";
import { click, drag } from "./support/editor";
import { test } from "./support/test";
import {
  expectEcho,
  field,
  panelRow,
  rowError,
  rowHint,
  run,
  selectInTree,
  start,
  typeInRow,
  undo,
  value,
} from "./support/panel";

// Feature 017, User Story 1: a property bound to an expression, from the panel.

async function twoRects(page: import("@playwright/test").Page) {
  await run(page, "Rect(x=100, y=100, w=200, h=50, name='title')");
  await run(page, "Rect(x=100, y=400, w=80, h=30, name='label')");
}

test("typing =expression binds a field, shows the expression and follows its source", async ({
  page,
}) => {
  const editor = await start(page);
  await twoRects(page);
  await selectInTree(page, "rect2");
  // While typing, the note says what the expression gives.
  await field(page, "y").fill("=title.y + 50");
  await expect(rowHint(page, "y")).toHaveText("→ 150");
  await field(page, "y").press("Enter");
  await expectEcho(page, 'rect2.y = expr("title.y + 50")');
  await expect(page.getByTestId("bound-y")).toBeVisible();
  await expect(panelRow(page, "y")).toHaveAttribute("data-source", "bound");
  // Unfocused, the field shows the value; focused, the expression.
  await expect(field(page, "y")).toHaveValue("150");
  await field(page, "y").focus();
  await expect(field(page, "y")).toHaveValue("= title.y + 50");
  await field(page, "y").press("Escape");
  await expect(field(page, "y")).toHaveValue("150");

  // Moving the source moves the label.
  await run(page, "title.y = 300");
  await expect(field(page, "y")).toHaveValue("350");

  // One undo takes the binding away.
  await undo(page);
  await undo(page);
  await expect(page.getByTestId("bound-y")).toHaveCount(0);
  await editor.stop();
});

test("an expression that is wrong is refused with a position, before it is committed", async ({
  page,
}) => {
  const editor = await start(page);
  await twoRects(page);
  await selectInTree(page, "rect2");
  const input = field(page, "y");
  await input.fill("=title.y +");
  // While typing, a pause marks the field (red border, message on hover) and moves nothing.
  await expect(input).toHaveAttribute("title", /\(at 9\)/);
  await expect(rowError(page, "y")).toHaveCount(0);
  await input.fill("=nosuch.y");
  await expect(input).toHaveAttribute("title", /unknown name/);
  await expect(rowError(page, "y")).toHaveCount(0);
  await input.press("Enter");
  await expect(rowError(page, "y")).toContainText("unknown name");
  await expect(page.getByTestId("bound-y")).toHaveCount(0);
  await editor.stop();
});

test("Unbind in the label menu stores the current value", async ({ page }) => {
  const editor = await start(page);
  await twoRects(page);
  await selectInTree(page, "rect2");
  await typeInRow(page, "y", "=title.y + 50");
  await page.getByTestId("label-y").click();
  await page.getByTestId("menu-unbind-y").click();
  await expectEcho(page, 'rect2.unbind("y")');
  await expect(page.getByTestId("bound-y")).toHaveCount(0);
  await expect(await value(page, "rect2.y")).toHaveText("150");
  await run(page, "title.y = 0");
  await expect(await value(page, "rect2.y")).toHaveText("150");
  await editor.stop();
});

test("the canvas draws a line from what a selection reads", async ({ page }) => {
  const editor = await start(page);
  await twoRects(page);
  await selectInTree(page, "rect2");
  await typeInRow(page, "y", "=title.y + 50");
  await expect(panelRow(page, "y")).toBeVisible();
  await expect(page.locator("[data-testid^='binding-line']").first()).toBeVisible();
  await editor.stop();
});

test("Bind to element binds y to the element picked on the canvas, keeping the place", async ({ page }) => {
  const editor = await start(page);
  await twoRects(page);
  await selectInTree(page, "rect2");
  await page.getByTestId("label-y").click();
  await page.getByTestId("menu-bind-y").click();
  await expect(page.getByTestId("pick-banner")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("pick-banner")).toHaveCount(0);
  await page.getByTestId("label-y").click();
  await page.getByTestId("menu-bind-y").click();
  // rect1 (title) is at 100..300 x 100..150 on the slide.
  await click(page, 150, 120);
  await expect(page.getByTestId("pick-banner")).toHaveCount(0);
  await expect(page.getByTestId("bound-y")).toBeVisible();
  await expect(field(page, "y")).toHaveValue("400");
  await run(page, "title.h = 100");
  await expect(field(page, "y")).toHaveValue("450");
  await editor.stop();
});

test("Bind x & y to element binds both axes at once, keeping the place", async ({ page }) => {
  const editor = await start(page);
  await twoRects(page);
  await selectInTree(page, "rect2");
  await page.getByTestId("label-x").click();
  await page.getByTestId("menu-bind-pos-x").click();
  await click(page, 150, 120);
  await expect(page.getByTestId("bound-x")).toBeVisible();
  // The y of a bound pair shows its value; the expression is edited on x.
  await expect(field(page, "y")).toHaveAttribute("readonly", "");
  await run(page, "title.x = 200; title.y = 200");
  await expect(await value(page, "label.x")).toHaveText("200");
  await editor.stop();
});

test("dragging a bound element changes the offset in its expression", async ({ page }) => {
  const editor = await start(page);
  await twoRects(page);
  await run(page, "label.y = title.ref.y + 300");
  await selectInTree(page, "rect2");
  await drag(page, [140, 415], [140, 445]);
  await field(page, "y").focus();
  await expect(field(page, "y")).toHaveValue("= title.y + 330");
  await editor.stop();
});
