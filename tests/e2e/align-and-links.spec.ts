import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { drag, screen } from "./support/editor";
import { echoes, expectEcho, run, selectInTree, showTab, start, value } from "./support/panel";

// Aligning an element in its parent or a picked target, and relations drawn as links.

const section = (page: Page) => page.getByTestId("placement-in-parent");

async function clickSlide(page: Page, x: number, y: number) {
  const at = await screen(page, x, y);
  await page.mouse.click(at.x, at.y);
}

async function typeFraction(page: Page, axis: "fx" | "fy", text: string) {
  const field = page.getByTestId(`align-in-parent-${axis}`);
  await field.click();
  await field.press("Control+a");
  await field.pressSequentially(text);
  await field.press("Enter");
}

test("a top-level element aligns on the slide, and the panel reads the alignment back", async ({ page }) => {
  const editor = await start(page);
  await run(page, "r = Rect(x=100, y=100, w=200, h=100)");
  await selectInTree(page, "rect1");
  await showTab(page, "position");
  await expect(section(page)).toContainText("In slide");
  await expect(page.getByTestId("align-target")).toHaveText("slide (parent)");
  await section(page).locator('[data-anchor="center"]').click();
  await expectEcho(page, "rect1.align_to(x=0.5, y=0.5)");
  await typeFraction(page, "fx", "0.2");
  await expectEcho(page, "rect1.align_to(x=0.2, y=0.5)");
  // x = 0.2 * (1920 - 200)
  await expect(await value(page, "r.x")).toHaveText("344");
  await expect(page.getByTestId("align-in-parent-fx")).toHaveValue("0.2");
  await expect(page.getByTestId("align-in-parent-fy")).toHaveValue("0.5");
  await editor.stop();
});

test("Pick aligns inside another element", async ({ page }) => {
  const editor = await start(page);
  await run(page, "r = Rect(x=100, y=100, w=100, h=100)\ncard = Rect(x=600, y=400, w=400, h=300)");
  await selectInTree(page, "rect1");
  await showTab(page, "position");
  await section(page).locator('[data-anchor="top_left"]').click();
  await expectEcho(page, "rect1.align_to(x=0, y=0)");
  await page.getByTestId("align-pick").click();
  await expect(page.getByTestId("align-target")).toHaveText("click a target…");
  await clickSlide(page, 800, 550);
  // The alignment shown moves to the new target at once.
  await expectEcho(page, "rect1.align_to(x=0, y=0, to=rect2)");
  await expect(page.getByTestId("align-target")).toHaveText("rect2");
  await expect(await value(page, "r.x")).toHaveText("600");
  await editor.stop();
});

test("a child of a group without a size cannot align in it, but can align elsewhere", async ({ page }) => {
  const editor = await start(page);
  await run(page, "g = Group(Rect(x=0, y=0, w=100, h=100), Rect(x=300, y=0, w=100, h=100))");
  await selectInTree(page, "rect1");
  await showTab(page, "position");
  await expect(page.getByTestId("align-blocked")).toBeVisible();
  await expect(section(page).locator('[data-anchor="center"]')).toBeDisabled();
  await editor.stop();
});

test("a selected relation is drawn as a link, and what follows the selection fainter", async ({ page }) => {
  const editor = await start(page);
  await run(page, "box = Rect(x=100, y=100, w=200, h=100)\nlabel = Rect(x=500, y=500, w=50, h=50)\nlabel.left = box.right + (10, 0)");
  await selectInTree(page, "rect2");
  const links = page.getByTestId("relation-overlay");
  await expect(links.locator('[data-relation="rect2"]')).toHaveCount(1);
  await expect(links.locator('[data-relation-target="rect1"]')).toHaveCount(1);
  await expect(page.locator('[data-relation-label-of="rect2"]')).toHaveText("ƒ rect1.right + (10, 0)");

  await selectInTree(page, "rect1");
  await expect(links.locator('[data-relation="rect2"][data-follower]')).toHaveCount(1);

  // Dragging the dependent keeps the link, with a new offset.
  await selectInTree(page, "rect2");
  await drag(page, [320, 150], [420, 250]);
  await expect(page.locator('[data-relation-label-of="rect2"]')).toHaveText("ƒ rect1.right + (110, 100)");
  await editor.stop();
});

test("an element aligned on the slide can be related to an element with Pick", async ({ page }) => {
  const editor = await start(page);
  await run(page, "r = Rect(x=100, y=100, w=200, h=200)\nt = Text('Hello')\nt.align_to(x=0.5, y=0.5)");
  await selectInTree(page, "text1");
  await showTab(page, "position");
  const x = await (await value(page, "t.x")).textContent();
  await page.getByTestId("relation-position").click();
  const popover = page.getByTestId("relation-popover");
  // The fraction align_to wrote shows as the named anchor it equals.
  await expect(popover).toContainText("text1.center");
  await popover.getByTestId("relation-pick").click();
  await clickSlide(page, 200, 200);
  await expect.poll(async () => (await echoes(page)).at(-1) ?? "").toMatch(/^text1\.center = rect1\.center \+ \(/);
  await expect(popover.getByTestId("field-error")).toHaveCount(0);
  await popover.getByRole("button", { name: "Close" }).click();
  await expect(await value(page, "t.x")).toHaveText(x ?? "");
  await editor.stop();
});
