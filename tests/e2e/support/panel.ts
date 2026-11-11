import { type Locator, type Page, expect } from "@playwright/test";
import { log } from "./timeline";

export { run, value, start, prompt, log } from "./timeline";

/** The panel row for a console member, such as `w` or `fill`. */
export function panelRow(page: Page, member: string): Locator {
  return page.getByTestId("properties-panel").locator(`[data-member="${member}"]`);
}

/** The input of a row's field. */
export function field(page: Page, member: string): Locator {
  return page.getByTestId("properties-panel").getByTestId(`field-${member}`);
}

/** Types into a field and confirms with Enter, as the author would. */
export async function typeInRow(page: Page, member: string, text: string): Promise<void> {
  const input = field(page, member).first();
  await input.click();
  await input.press("Control+a");
  await input.pressSequentially(text);
  await input.press("Enter");
}

/** The error under a row's field. */
export function rowError(page: Page, member: string): Locator {
  return panelRow(page, member).getByTestId("field-error").first();
}

/** The hint under a row's field. */
export function rowHint(page: Page, member: string): Locator {
  return panelRow(page, member).getByTestId("field-hint").first();
}

/** The console's echo lines (`# …`) so far. */
export async function echoes(page: Page): Promise<string[]> {
  return log(page)
    .locator('[data-kind="echo"]')
    .allTextContents()
    .then((lines) => lines.map((l) => l.replace(/^# /, "")));
}

/** The last echo line. */
export async function lastEcho(page: Page): Promise<string | undefined> {
  return (await echoes(page)).at(-1);
}

/** Waits until a new echo equal to `text` arrives. */
export async function expectEcho(page: Page, text: string): Promise<void> {
  await expect.poll(() => lastEcho(page)).toBe(text);
}

/** How many echo lines there are, for counting one echo per action (SC-006). */
export async function echoCount(page: Page): Promise<number> {
  return (await echoes(page)).length;
}

/** Selects elements as the console would, through the tree. */
export async function selectInTree(page: Page, ...ids: string[]): Promise<void> {
  for (const [i, id] of ids.entries()) {
    await page.locator(`[data-element-row="${id}"]`).click({ modifiers: i ? ["Control"] : [] });
  }
}

/** Undoes once, the way Ctrl+Z does, with the keyboard off any field. */
export async function undo(page: Page): Promise<void> {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("Control+z");
}
