import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { launch, open } from "./support/editor";
import { run, selectInTree, value } from "./support/panel";
import { echoes, lastEcho } from "./support/tools";

// Feature 016, US4: Ctrl+] and Ctrl+[ move the selection in painting order. The keys are sent by
// physical key (`code`), as on a layout where the brackets need AltGr.

async function treeIds(page: Page): Promise<(string | null)[]> {
  return page
    .locator("[data-element-row]")
    .evaluateAll((rows) => rows.map((row) => row.getAttribute("data-element-row")));
}

async function press(page: Page, code: string, modifiers: { ctrl?: boolean; shift?: boolean } = { ctrl: true }) {
  await page.evaluate(
    ({ code, ctrl, shift }) => {
      const target = document.querySelector<HTMLElement>("[data-testid=slide]") ?? document.body;
      target.dispatchEvent(
        new KeyboardEvent("keydown", {
          code,
          key: "x", // the character a layout gives; the shortcut must not depend on it
          ctrlKey: Boolean(ctrl),
          shiftKey: Boolean(shift),
          bubbles: true,
          cancelable: true,
        }),
      );
    },
    { code, ctrl: modifiers.ctrl, shift: modifiers.shift },
  );
}

const THREE = "Rect(x=100, y=100, w=300, h=200); Rect(x=200, y=150, w=300, h=200); Rect(x=300, y=200, w=300, h=200)";

test("Ctrl+Shift+] brings the bottom rectangle to the front and echoes it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, THREE);
  await selectInTree(page, "rect1");
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await press(page, "BracketRight", { ctrl: true, shift: true });
  await expect.poll(() => lastEcho(page)).toBe("rect1.send_to_front()");
  await expect.poll(() => treeIds(page)).toEqual(["rect2", "rect3", "rect1"]);

  await press(page, "BracketLeft", { ctrl: true, shift: true });
  await expect.poll(() => lastEcho(page)).toBe("rect1.send_to_back()");
  await expect.poll(() => treeIds(page)).toEqual(["rect1", "rect2", "rect3"]);
  await editor.stop();
});

test("Ctrl+] and Ctrl+[ move one place, and at the edge nothing is echoed", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, THREE);
  await selectInTree(page, "rect2");
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await press(page, "BracketRight");
  await expect.poll(() => treeIds(page)).toEqual(["rect1", "rect3", "rect2"]);
  await press(page, "BracketRight");
  const echoed = (await echoes(page)).length;
  await press(page, "BracketRight"); // already last: nothing happens
  await press(page, "BracketLeft");
  // Messages are handled in order: once the later one has taken effect, the edge press has been
  // handled too, and left no echo of its own.
  await expect.poll(() => treeIds(page)).toEqual(["rect1", "rect2", "rect3"]);
  expect((await echoes(page)).length).toBe(echoed + 1);
  await editor.stop();
});

test("the keys act on the text, not the elements, while typing in the console", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, THREE);
  await selectInTree(page, "rect1");
  await page.getByTestId("console-prompt").locator(".cm-content").click();
  const echoed = (await echoes(page)).length;
  await page.keyboard.press("Control+BracketRight");
  await page.keyboard.press("Control+a");
  await page.keyboard.press("Delete");
  // Messages are handled in order, so once this answers, the earlier ones have been.
  await value(page, "1");
  expect((await echoes(page)).length).toBe(echoed);
  await expect.poll(() => treeIds(page)).toEqual(["rect1", "rect2", "rect3"]);
  await editor.stop();
});
