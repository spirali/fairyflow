import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { click, elementRow, launch, open } from "./support/editor";
import { chooseTool } from "./support/tools";

const log = (page: Page) => page.getByTestId("console-log");
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const placeholder = (page: Page) => page.getByTestId("run-placeholder");

async function rects(page: Page, count = 2) {
  await page.getByTestId("console-prompt").locator(".cm-content").click();
  await page.keyboard.insertText(
    `for i in range(${count}): Rect(x=100 + i * 400, y=100, w=100, h=100)`,
  );
  await page.keyboard.press("Shift+Enter");
  await expect(log(page)).toContainText(count === 1 ? "created 1 element" : `created ${count} elements`);
}

test("the toolbar has Group, Column and Row after the tools", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  const paint = page.getByTestId("new-drawing");
  const group = button(page, "Group");
  await expect(group).toBeVisible();
  await expect(button(page, "Column")).toBeVisible();
  await expect(button(page, "Row")).toBeVisible();
  const [a, b] = [await paint.boundingBox(), await group.boundingBox()];
  expect(b!.x).toBeGreaterThan(a!.x);
  await editor.stop();
});

test("Column with nothing selected adds a placeholder, and one undo removes it", async ({
  page,
}) => {
  const editor = await launch();
  await open(page, editor);
  await button(page, "Column").click();
  await expect(log(page)).toContainText("Column()");
  await expect(placeholder(page)).toBeVisible();
  await expect(placeholder(page)).toHaveText("column");
  const box = (await placeholder(page).boundingBox())!;
  const slide = (await page.getByTestId("slide").boundingBox())!;
  expect(Math.abs(box.x + box.width / 2 - (slide.x + slide.width / 2))).toBeLessThan(40);
  expect(Math.abs(box.y + box.height / 2 - (slide.y + slide.height / 2))).toBeLessThan(40);
  await expect(elementRow(page, "column1")).toHaveAttribute("data-selected", "true");

  await page.keyboard.press("Control+z");
  await expect(placeholder(page)).toHaveCount(0);
  await expect(elementRow(page, "column1")).toHaveCount(0);
  await editor.stop();
});

test("adding an item removes the placeholder", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await button(page, "Column").click();
  await expect(placeholder(page)).toBeVisible();
  // Nothing to copy yet, so no "+ item"; the text tool creates inside the selected column.
  await expect(page.getByTestId("add-item")).toHaveCount(0);
  await chooseTool(page, "t");
  const box = (await placeholder(page).boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(page.getByTestId("markup-text").locator(".cm-content")).toBeFocused();
  await page.keyboard.type("Point");
  await page.keyboard.press("Escape");
  await expect(log(page)).toContainText('column1.add(Text("Point"), 0)');
  await expect(placeholder(page)).toHaveCount(0);
  await expect(page.getByTestId("add-item")).toHaveCount(1);
  // Undoing the item brings the placeholder back; undoing again removes the column.
  await page.keyboard.press("Control+z");
  await expect(placeholder(page)).toHaveCount(1);
  await page.keyboard.press("Control+z");
  await expect(elementRow(page, "column1")).toHaveCount(0);
  await editor.stop();
});

test("Row wraps two selected rectangles", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await rects(page);
  await click(page, 150, 150);
  await click(page, 550, 150, ["Shift"]);
  await button(page, "Row").click();
  await expect(log(page)).toContainText("Row(rect1, rect2");
  await expect(elementRow(page, "row1")).toBeVisible();
  await expect(placeholder(page)).toHaveCount(0);
  await editor.stop();
});

test("Group is disabled with nothing selected, with the reason", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  const group = button(page, "Group");
  await expect(group).toBeDisabled();
  await expect(group).toHaveAttribute("title", /needs at least one element/);
  await editor.stop();
});

test("Column wraps a single selected rectangle", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await rects(page, 1);
  await click(page, 150, 150);
  await button(page, "Column").click();
  await expect(log(page)).toContainText("Column(rect1)");
  await expect(elementRow(page, "column1")).toBeVisible();
  await editor.stop();
});

test("a click inside the placeholder selects the empty column", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await rects(page, 1);
  await click(page, 950, 520);
  await page.keyboard.press("Escape");
  await button(page, "Column").click();
  await expect(placeholder(page)).toBeVisible();
  await click(page, 5, 5);
  await expect(elementRow(page, "column1")).not.toHaveAttribute("data-selected", "true");
  const box = (await placeholder(page).boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(elementRow(page, "column1")).toHaveAttribute("data-selected", "true");
  await editor.stop();
});

test("the present window shows no placeholder", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await button(page, "Column").click();
  await expect(placeholder(page)).toBeVisible();
  const popup = page.waitForEvent("popup");
  await page.getByTestId("present-button").getByRole("button").first().click();
  const present = await popup;
  await expect(present.getByTestId("present-canvas")).toBeVisible();
  await expect(present.getByTestId("run-placeholder")).toHaveCount(0);
  await editor.stop();
});
