import { expect } from "@playwright/test";
import { test } from "./support/test";
import {
  echoCount,
  expectEcho,
  field,
  panelRow,
  rowHint,
  run,
  selectInTree,
  start,
  typeInRow,
  value,
} from "./support/panel";

// Quickstart §2 (User Story 2): animated values are edited by the same rules as canvas drags.

async function animated(page: import("@playwright/test").Page) {
  await run(page, "r = Rect(x=0, y=100)\ncue()\nr.key(y=100, at=0, segment=2)\nr.key(y=500, at=1, segment=2)");
  await run(page, "playhead.go(2, 0.5)");
  await selectInTree(page, "rect1");
}

test("between keys, an edit shifts the whole track and says so while typing", async ({ page }) => {
  const editor = await start(page);
  await animated(page);
  const y = panelRow(page, "y");
  await expect(y).toHaveAttribute("data-state", "interpolated");
  await expect(y.getByTestId("marker-y")).toHaveAttribute("data-marker", "interpolated");
  await expect(field(page, "y")).toHaveValue("300");
  await field(page, "y").click();
  await field(page, "y").press("Control+a");
  await field(page, "y").pressSequentially("322");
  await expect(rowHint(page, "y")).toContainText("Moving all keyframes of y (2 keyframes)");
  await field(page, "y").press("Enter");
  await expectEcho(page, "rect1.y = 322");
  await expect(await value(page, "[k[2] for k in rect1.keys('y')]")).toHaveText("[122, 522]");
  await editor.stop();
});

test("on a key, an edit changes that key only", async ({ page }) => {
  const editor = await start(page);
  await animated(page);
  await run(page, "playhead.go(2, 1)");
  await expect(panelRow(page, "y")).toHaveAttribute("data-state", "on_key");
  await typeInRow(page, "y", "600");
  await expectEcho(page, "rect1.y = 600");
  await expect(await value(page, "[k[2] for k in rect1.keys('y')]")).toHaveText("[100, 600]");
  await editor.stop();
});

test("with record on, an edit makes a key at the playhead", async ({ page }) => {
  const editor = await start(page);
  await animated(page);
  await page.getByTestId("record").click();
  await typeInRow(page, "opacity", "0.5");
  await expectEcho(page, "rect1.opacity = 0.5");
  await expect(await value(page, "len(rect1.keys('opacity'))")).toHaveText("1");
  await editor.stop();
});

test("the marker jumps to the next key and clears the track", async ({ page }) => {
  const editor = await start(page);
  await animated(page);
  await panelRow(page, "y").getByTestId("marker-y").click();
  await expect(panelRow(page, "y")).toHaveAttribute("data-state", "on_key");
  await expect(field(page, "y")).toHaveValue("500");
  const before = await echoCount(page);
  await panelRow(page, "y").getByTestId("marker-y").click({ button: "right" });
  await page.getByTestId("clear-track-y").click();
  await expectEcho(page, 'rect1.clear_key("y")');
  expect(await echoCount(page)).toBe(before + 1);
  await expect(panelRow(page, "y")).toHaveAttribute("data-state", "static");
  await editor.stop();
});

test("during playback the fields are read-only and follow the playhead", async ({ page }) => {
  const editor = await start(page);
  await animated(page);
  await run(page, "playhead.go(2, 0)");
  await page.getByTestId("slide").click({ position: { x: 5, y: 5 } });
  await selectInTree(page, "rect1");
  await page.keyboard.press("Space");
  await expect(field(page, "y")).toHaveAttribute("readonly", "");
  await expect.poll(async () => Number(await field(page, "y").inputValue())).toBeGreaterThan(100);
  await editor.stop();
});
