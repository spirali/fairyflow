import { type Page, expect, test } from "@playwright/test";
import { drag, elementRow, launch, open, tempProject } from "./support/editor";

const prompt = (page: Page) => page.getByTestId("console-prompt").locator(".cm-content");
const log = (page: Page) => page.getByTestId("console-log");

async function run(page: Page, command: string) {
  await prompt(page).click();
  await page.keyboard.insertText(command);
  await page.keyboard.press("Shift+Enter");
  // A cell clears when it succeeds, and a second run is refused until then.
  await expect(prompt(page)).not.toContainText(command.split("\n")[0]);
}

async function start(page: Page) {
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, "box = Rect(x=100, y=100, w=200, h=100)");
  await run(page, "label = Rect(x=500, y=500, w=50, h=50)");
  await run(page, "label.left = box.right + (10, 0)");
  await expect(log(page)).toContainText("moved 1 element");
}

async function value(page: Page, expression: string) {
  await run(page, `print(${expression})`);
  return log(page).locator('[data-kind="output"]').last();
}

test("a plain drag of a related element offers Undo", async ({ page }) => {
  await start(page);
  await drag(page, [320, 150], [420, 250]);
  await expect(page.getByText("replaced a relation")).toBeVisible();
  await page.getByRole("button", { name: "Undo" }).click();
  await run(page, "box.move(10, 0)");
  await expect(await value(page, "label.x")).toHaveText("320");
});

test("an Alt-drag keeps the relation", async ({ page }) => {
  await start(page);
  await page.keyboard.down("Alt");
  await drag(page, [320, 150], [420, 150]);
  await page.keyboard.up("Alt");
  await expect(page.getByText("replaced a relation")).toHaveCount(0);
  await run(page, "box.move(100, 0)");
  await expect(await value(page, "label.x")).toHaveText("510");
});

test("a child chosen in the tree drags correctly inside a scaled group", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, "a = Rect(x=100, y=100, w=100, h=100)");
  await run(page, "b = Rect(x=300, y=300, w=100, h=100)");
  await run(page, "g = Group(a, b)\ng.scale = 2");
  await expect(log(page)).toContainText("created 1 element");
  await elementRow(page, "rect1").click();
  // The child spans -50 to 150 on the slide.
  await drag(page, [50, 50], [90, 50]);
  await expect(await value(page, "a.x")).toHaveText("-10");
  await expect(await value(page, "a.w")).toHaveText("200");
});
