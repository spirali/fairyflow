import { type Page, expect } from "@playwright/test";
import { launch, open, tempProject } from "./editor";

export const prompt = (page: Page) => page.getByTestId("console-prompt").locator(".cm-content");
export const log = (page: Page) => page.getByTestId("console-log");
export const thumb = (page: Page, index: number) => page.locator(`[data-segment="${index}"]`);

export async function run(page: Page, command: string) {
  await prompt(page).click();
  await page.keyboard.insertText(command);
  await page.keyboard.press("Shift+Enter");
  await expect(prompt(page)).not.toContainText(command.split("\n")[0]);
}

export async function value(page: Page, expression: string) {
  await run(page, `print(${expression})`);
  return log(page).locator('[data-kind="output"]').last();
}

export async function start(page: Page) {
  const editor = await launch(tempProject());
  await open(page, editor);
  return editor;
}

/** Takes keyboard focus off the prompt so the timeline's keys apply. */
export async function focusCanvas(page: Page) {
  await page.getByTestId("timeline-ruler").locator("..").locator("..").click({
    position: { x: 2, y: 80 },
  });
}
