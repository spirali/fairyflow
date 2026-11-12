import { type Locator, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { basename } from "node:path";
import { screen } from "./editor";
import { echoes } from "./panel";

export { echoes };

/** Chooses a tool with its key, with the canvas focused. */
export async function chooseTool(page: Page, key: string): Promise<void> {
  // A key typed in a field (the console prompt, an editor) is not a shortcut.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press(key);
}

export function toolButton(page: Page, tool: string): Locator {
  return page.locator(`[data-tool="${tool}"]`);
}

export async function isLocked(page: Page, tool: string): Promise<boolean> {
  return (await toolButton(page, tool).getAttribute("data-locked")) === "true";
}

export async function activeTool(page: Page): Promise<string | null> {
  return page.locator('[data-tool][aria-pressed="true"]').getAttribute("data-tool");
}

/** The last echo line, without the `# `. */
export async function lastEcho(page: Page): Promise<string | undefined> {
  return (await echoes(page)).at(-1);
}

/**
 * How many undo steps there are: presses Ctrl+Z until the editor reports nothing left to undo,
 * then redoes them all, so the document is as it was.
 */
export async function undoCount(page: Page): Promise<number> {
  const editor = page.getByTestId("editor");
  const canUndo = async () => (await editor.getAttribute("data-can-undo")) === "true";
  // Ctrl+Z inside a text field undoes its text, not the document.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  let count = 0;
  while ((await canUndo()) && count < 100) {
    await page.keyboard.press("Control+z");
    count += 1;
    await page.waitForTimeout(50);
  }
  for (let i = 0; i < count; i++) {
    await page.keyboard.press("Control+Shift+z");
    await page.waitForTimeout(50);
  }
  return count;
}

/** Drops files from disk on the canvas at a slide point, as a file manager would. */
export async function dropFiles(page: Page, paths: string[], at: [number, number]): Promise<void> {
  const files = paths.map((path) => ({
    name: basename(path),
    bytes: [...readFileSync(path)],
  }));
  const point = await screen(page, ...at);
  await page.evaluate(
    ({ files, point }) => {
      const transfer = new DataTransfer();
      for (const file of files) {
        transfer.items.add(new File([new Uint8Array(file.bytes)], file.name));
      }
      const target = document.querySelector("[data-testid=slide]")!;
      for (const type of ["dragenter", "dragover", "drop"]) {
        target.dispatchEvent(
          new DragEvent(type, {
            bubbles: true,
            cancelable: true,
            clientX: point.x,
            clientY: point.y,
            dataTransfer: transfer,
          }),
        );
      }
    },
    { files, point },
  );
}
