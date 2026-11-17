import { expect } from "@playwright/test";
import { test } from "./support/test";
import { pixel } from "./support/editor";
import {
  echoCount,
  expectEcho,
  field,
  panelRow,
  rowError,
  run,
  selectInTree,
  showing,
  start,
  typeInRow,
  undo,
  value,
} from "./support/panel";

// Quickstart §1 (User Story 1): every property shown and editable, one undo step and one echo each.

test("typed values change the slide, echo, and undo in one step each", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Rect(x=100, y=100, w=200, h=100)");
  await selectInTree(page, "rect1");
  await expect(page.getByTestId("panel-title")).toHaveText("rect1");

  await typeInRow(page, "w", "300");
  await expectEcho(page, "rect1.w = 300");
  await expect(await value(page, "rect1.w")).toHaveText("300");

  await typeInRow(page, "fill", "#ff8800");
  await expectEcho(page, 'rect1.fill = "#ff8800"');
  await expect.poll(() => pixel(page, 150, 150)).toEqual([0xff, 0x88, 0x00]);

  await typeInRow(page, "opacity", "0.5");
  await expectEcho(page, "rect1.opacity = 0.5");

  await undo(page);
  await expect(await value(page, "rect1.opacity")).toHaveText("1");
  await undo(page);
  await expect(await value(page, "rect1.fill")).toContainText("#968ae0");
  await editor.stop();
});

test("a value that is not valid is refused next to the field", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Rect(x=100, y=100)");
  await selectInTree(page, "rect1");
  const before = await echoCount(page);
  await typeInRow(page, "w", "-5");
  await expect(rowError(page, "w")).toContainText("rect1.w");
  await expect(field(page, "w")).toHaveValue("-5");
  expect(await echoCount(page)).toBe(before);
  await expect(await value(page, "rect1.w")).toHaveText("200");
  // Escape shows the current value again.
  await field(page, "w").focus();
  await field(page, "w").press("Escape");
  await expect(field(page, "w")).toHaveValue("200");
  await editor.stop();
});

test("arrow keys and label drags preview live and commit once", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Rect(x=100, y=100, w=200, h=100)");
  await selectInTree(page, "rect1");
  const before = await echoCount(page);
  await field(page, "w").focus();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Shift+ArrowUp");
  await expectEcho(page, "rect1.w = 212");
  expect(await echoCount(page)).toBe(before + 1);

  // Dragging the label 30 px to the right: live, then one command on release.
  const label = (await panelRow(page, "w").getByTestId("label-w").boundingBox())!;
  await page.mouse.move(label.x + 5, label.y + label.height / 2);
  await page.mouse.down();
  await page.mouse.move(label.x + 20, label.y + label.height / 2, { steps: 3 });
  await page.mouse.move(label.x + 35, label.y + label.height / 2, { steps: 3 });
  await page.mouse.up();
  await expectEcho(page, "rect1.w = 242");
  expect(await echoCount(page)).toBe(before + 2);
  await undo(page);
  await expect(await value(page, "rect1.w")).toHaveText("212");
  await editor.stop();
});

test("optional properties switch on and off", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Rect(x=100, y=100)");
  await selectInTree(page, "rect1");
  await showing(page, panelRow(page, "stroke"));
  await panelRow(page, "stroke").getByTestId("switch-stroke").click();
  await expect.poll(async () => (await value(page, "rect1.stroke")).textContent()).not.toBe("None");
  await panelRow(page, "stroke").getByTestId("switch-stroke").click();
  await expectEcho(page, "rect1.stroke = None");
  await editor.stop();
});

test("renaming from the header follows the naming rules", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Rect(x=100, y=100)\nRect(x=400, y=100, name='taken')");
  await selectInTree(page, "rect1");
  await page.getByTestId("panel-rename").click();
  await page.keyboard.insertText("box");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("panel-title")).toHaveText("box");
  await page.getByTestId("panel-rename").click();
  await page.keyboard.press("Control+a");
  await page.keyboard.insertText("taken");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("rename-error")).toBeVisible();
  await editor.stop();
});

test("no selection shows a hint", async ({ page }) => {
  const editor = await start(page);
  await expect(page.getByTestId("panel-hint")).toHaveText("Select an element to see its properties.");
  await editor.stop();
});

test("a deleted element clears the panel", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Rect(x=100, y=100)");
  await selectInTree(page, "rect1");
  await field(page, "w").fill("250");
  // Leaving the field commits it, as one console command; deleting waits for it, since the
  // console runs one command at a time.
  await page.getByTestId("panel-header").click();
  await expectEcho(page, "rect1.w = 250");
  await run(page, "rect1.delete()");
  await expect(page.getByTestId("panel-hint")).toBeVisible();
  await editor.stop();
});
