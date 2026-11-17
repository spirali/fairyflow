import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { drag, launch, open, tempProject } from "./support/editor";
import { field, showTab } from "./support/panel";

// Feature 012, User Story 1: one path kind, edited with the node tool (quickstart §2).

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

async function slideClick(page: Page, x: number, y: number) {
  const box = (await page.getByTestId("slide").boundingBox())!;
  const scale = box.width / 1920;
  await page.mouse.click(box.x + x * scale, box.y + y * scale);
}

test("lines, arrows and pen paths are paths edited with the node tool", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await page.keyboard.press("l");
  await drag(page, [100, 900], [600, 900]);
  await page.keyboard.press("a");
  await drag(page, [100, 400], [900, 400]);
  await page.keyboard.press("p");
  await slideClick(page, 1200, 300);
  await slideClick(page, 1500, 300);
  await page.keyboard.press("Enter");
  await expect(await value(page, "[e.kind for e in scene.elements]")).toHaveText(
    "['path', 'path', 'path']",
  );

  // N, then a click on the arrow: its nodes show at once.
  await slideClick(page, 1800, 1000);
  await page.keyboard.press("n");
  await expect(page.getByTitle("Node tool (N)")).toHaveAttribute("aria-pressed", "true");
  await slideClick(page, 500, 400);
  await expect(page.getByTestId("node-overlay")).toHaveAttribute("data-node-count", "2");
  await expect(page.locator("[data-pinned-end]")).toHaveCount(2);

  // A drag on the segment bends it, in one undo step.
  await drag(page, [500, 400], [500, 300]);
  await expect(log(page)).toContainText("path2.nodes[0].out = (");
  await run(page, "undo()");
  await expect(await value(page, "path2.nodes[0].out")).toHaveText("None");

  // The arrow's end node moves alone.
  await drag(page, [900, 400], [900, 600]);
  await expect(log(page)).toContainText("path2.nodes[1].move(0, 200)");
  await expect(await value(page, "(path2.start.x, path2.start.y)")).toHaveText("(100, 400)");

  // Escape goes back to select, keeping the selection.
  await slideClick(page, 500, 500);
  await page.keyboard.press("Escape");
  await expect(page.getByTitle("Select (V)")).toHaveAttribute("aria-pressed", "true");

  // With the select tool, a line's end handle drags that end.
  await slideClick(page, 300, 900);
  await drag(page, [600, 900], [700, 1000]);
  await expect(log(page)).toContainText("path1.nodes[1].move(100, 100)");

  // A pen path takes an end head in the panel.
  await run(page, "path3.select()");
  await showTab(page, "style");
  await field(page, "end_head").first().selectOption("triangle");
  await expect(log(page)).toContainText("path3.end_head = ");
  await expect(await value(page, "path3.end_head")).toHaveText("('triangle', 20)");
  await editor.stop();
});
