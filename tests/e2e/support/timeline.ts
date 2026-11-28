import { type Page, expect } from "@playwright/test";
import { launch, open, tempProject } from "./editor";

export const prompt = (page: Page) => page.getByTestId("console-prompt").locator(".cm-content");
export const log = (page: Page) => page.getByTestId("console-log");
export const thumb = (page: Page, index: number) => page.locator(`[data-segment="${index}"]`);

export async function run(page: Page, command: string) {
  const first = command.split("\n")[0];
  // A closing menu can hand the focus back to its trigger just after the prompt is clicked, and
  // the text would then go nowhere. Retry until the prompt really holds the command.
  await expect(async () => {
    await prompt(page).click();
    if (!((await prompt(page).textContent()) ?? "").includes(first)) {
      await page.keyboard.insertText(command);
    }
    await expect(prompt(page)).toContainText(first, { timeout: 1000 });
  }).toPass();
  // While an earlier command (such as one from the panel) is still running, the console ignores
  // the submit and keeps the text, so press again until it takes.
  await expect(async () => {
    if (((await prompt(page).textContent()) ?? "").includes(first)) await page.keyboard.press("Shift+Enter");
    await expect(prompt(page)).not.toContainText(first, { timeout: 1000 });
  }).toPass({ timeout: 15_000 });
}

export async function value(page: Page, expression: string) {
  await run(page, `print(${expression})`);
  return log(page).locator('[data-kind="output"]').last();
}

export async function start(page: Page, environment: Record<string, string> = {}) {
  const editor = await launch(tempProject(), environment);
  await open(page, editor);
  return editor;
}

/** Takes keyboard focus off the prompt so the timeline's keys apply. */
export async function focusCanvas(page: Page) {
  await page.getByTestId("timeline-ruler").locator("..").locator("..").click({
    position: { x: 2, y: 80 },
  });
}
