import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { echoCount, expectEcho, run, selectInTree, showTab, start, undo, value } from "./support/panel";

// Quickstart §4 (User Story 4): when an element exists, from the Lifetime section.

async function setup(page: Page) {
  await run(page, "r = Rect(x=100, y=100)\ncue('two')\ncue('three')\ncue()");
  await run(page, "playhead.go(3, 0)");
  await selectInTree(page, "rect1");
  await showTab(page, "lifetime");
}

const section = (page: Page) => page.getByTestId("lifetime");

test("Born here + fade makes the element appear in this segment with a fade", async ({ page }) => {
  const editor = await start(page);
  await setup(page);
  await section(page).getByTestId("born-here-fade").click();
  await expectEcho(page, "rect1.born_here()");
  await expect(section(page).getByTestId("lifetime-born")).toHaveValue("2");
  await expect(section(page).getByTestId("fade-in")).toHaveValue("0.3");
  await expect(await value(page, "r.fade_in")).toHaveText("0.3");
  await editor.stop();
});

test("born and dies menus, Dies here and Always are one undo step each", async ({ page }) => {
  const editor = await start(page);
  await setup(page);
  const before = await echoCount(page);
  await section(page).getByTestId("lifetime-born").selectOption("1");
  await expect(await value(page, "r.born")).toHaveText("2");
  await section(page).getByTestId("dies-here").click();
  await expect(await value(page, "r.dies")).toHaveText("3");
  await section(page).getByTestId("always").click();
  await expect(await value(page, "(r.born, r.dies)")).toHaveText("(None, None)");
  expect(await echoCount(page)).toBeGreaterThanOrEqual(before + 3);
  await undo(page);
  await expect(await value(page, "r.dies")).toHaveText("3");
  await editor.stop();
});

test("fades are edited in seconds and removed with none", async ({ page }) => {
  const editor = await start(page);
  await setup(page);
  const out = section(page).getByTestId("fade-out");
  await out.click();
  await out.press("Control+a");
  await out.pressSequentially("0.5");
  await out.press("Enter");
  await expectEcho(page, "rect1.fade_out = 0.5");
  await expect(out).toHaveValue("0.5");
  await out.click();
  await out.press("Control+a");
  await out.pressSequentially("none");
  await out.press("Enter");
  await expectEcho(page, "rect1.fade_out = None");
  await expect(await value(page, "r.keys('opacity')")).toHaveText("[]");
  await editor.stop();
});
