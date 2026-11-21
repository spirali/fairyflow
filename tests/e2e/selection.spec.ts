import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { click, drag, elementRow, launch, open, tempProject } from "./support/editor";

const prompt = (page: Page) => page.getByTestId("console-prompt").locator(".cm-content");
const log = (page: Page) => page.getByTestId("console-log");

async function run(page: Page, command: string) {
  await prompt(page).click();
  await page.keyboard.insertText(command);
  await page.keyboard.press("Shift+Enter");
  await expect(prompt(page)).not.toContainText(command.split("\n")[0]);
}

async function value(page: Page, expression: string) {
  await run(page, `print(${expression})`);
  return log(page).locator('[data-kind="output"]').last();
}

async function start(page: Page) {
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, "for i in range(3): Rect(x=100 + i * 400, y=200, w=200, h=200)");
  await expect(log(page)).toContainText("created 3 elements");
}

test("selecting from code shows on the canvas and can be dragged", async ({ page }) => {
  await start(page);
  await run(page, 'scene.pick("rect2", "rect3").select()');
  await expect(elementRow(page, "rect2")).toHaveAttribute("data-selected", "true");
  await expect(elementRow(page, "rect3")).toHaveAttribute("data-selected", "true");
  await expect(elementRow(page, "rect1")).not.toHaveAttribute("data-selected", "true");

  // Pressing on one selected element drags them all.
  await drag(page, [600, 300], [650, 340]);
  await expect(await value(page, "rect2.x")).toHaveText("550");
  await expect(await value(page, "rect3.x")).toHaveText("950");
  await expect(await value(page, "rect1.x")).toHaveText("100");
});

test("selecting with a click can be changed from code", async ({ page }) => {
  await start(page);
  await click(page, 200, 300);
  await expect(elementRow(page, "rect1")).toHaveAttribute("data-selected", "true");
  await run(page, "sel.y = 10");
  await expect(await value(page, "rect1.y")).toHaveText("10");
  await expect(await value(page, "rect2.y")).toHaveText("200");
});

test("a click on a sibling of the selected child selects it, not the column", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, 'Column(Text("one"), Text("two"), x=100, y=200, gap=40)');
  await run(page, 'scene.pick("text1").select()');
  await expect(elementRow(page, "text1")).toHaveAttribute("data-selected", "true");
  // The second text sits below the first inside the column.
  await run(page, "print(text2.y)");
  const y = Number((await log(page).locator('[data-kind="output"]').last().textContent()) ?? "0");
  await click(page, 120, y + 10);
  await expect(elementRow(page, "text2")).toHaveAttribute("data-selected", "true");
  await expect(elementRow(page, "column1")).not.toHaveAttribute("data-selected", "true");
});

test("the Expand button makes the selected rectangle fill the slide", async ({ page }) => {
  await start(page);
  const button = page.getByTestId("layout-button-expand");
  await expect(button).toBeDisabled();
  await run(page, 'scene.pick("rect1").select()');
  await expect(button).toBeEnabled();
  await button.click();
  await expect(await value(page, "(rect1.x, rect1.w, rect1.h)")).toHaveText("(0, 1920, 1080)");
  await expect(log(page)).toContainText('scene.pick("rect1").expand()');
});

test("dragging a resize handle resizes the rectangle and one undo restores it", async ({ page }) => {
  // Feature 022: eight handles on the selected rectangle; the server hit-tests the press.
  await start(page);
  await run(page, 'scene.pick("rect1").select()');
  const handle = page.getByTestId("resize-handle-r");
  await expect(handle).toBeVisible();
  await expect(page.getByTestId("resize-handle-tl")).toBeVisible();
  const box = (await handle.boundingBox())!;
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 25, y);
  await page.mouse.move(x + 50, y);
  await page.mouse.up();
  await expect(log(page)).toContainText("rect1.w = ");
  await expect(await value(page, "rect1.w")).not.toHaveText("200");
  await expect(await value(page, "rect1.x")).toHaveText("100");
  await run(page, "undo()");
  await expect(await value(page, "rect1.w")).toHaveText("200");
});
