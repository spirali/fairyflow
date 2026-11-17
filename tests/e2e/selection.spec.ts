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
