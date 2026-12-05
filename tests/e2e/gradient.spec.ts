import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { pixel } from "./support/editor";
import { expectEcho, field, panelRow, run, selectInTree, showing, start, undo, value } from "./support/panel";

// Feature 033, US1: a gradient fill from the properties panel, one echo and one undo step each.

async function typeIn(page: Page, name: string, text: string): Promise<void> {
  const input = field(page, name).first();
  await input.scrollIntoViewIfNeeded();
  await input.click();
  await input.press("Control+a");
  await input.pressSequentially(text);
  await input.press("Enter");
}

const same = (a: number[], b: number[]) => a.every((c, i) => Math.abs(c - b[i]) <= 2);

test("a fill switched to a gradient is edited, undone and switched back", async ({ page }) => {
  const editor = await start(page);
  await run(page, "r = Rect(x=100, y=100, w=600, h=300, fill='#3fa34d')");
  await selectInTree(page, "rect1");

  await showing(page, panelRow(page, "fill"));
  const mode = page.getByTestId("fill-mode");
  await mode.selectOption("gradient");
  await expectEcho(page, 'rect1.fill = gradient("#3fa34d", "#9fd1a6")');
  await expect(page.getByTestId("gradient-field")).toBeVisible();

  await typeIn(page, "fill_angle", "90");
  await expectEcho(page, 'rect1.fill = gradient("#3fa34d", "#9fd1a6", angle=90)');
  await expect.poll(async () => same(await pixel(page, 110, 250), await pixel(page, 690, 250))).toBe(false);

  await typeIn(page, "fill_stop_2", "#0000ff");
  await expectEcho(page, 'rect1.fill = gradient("#3fa34d", "#0000ff", angle=90)');
  await expect.poll(async () => (await pixel(page, 690, 250))[2]).toBeGreaterThan(200);

  await undo(page);
  await expect(await value(page, "r.fill")).toHaveText('gradient("#3fa34dff", "#9fd1a6ff", angle=90)');

  await mode.selectOption("solid");
  await expectEcho(page, 'rect1.fill = "#3fa34d"');
  await expect(field(page, "fill")).toHaveValue("#3fa34d");
  await expect.poll(() => pixel(page, 690, 250)).toEqual([0x3f, 0xa3, 0x4d]);
  await editor.stop();
});
