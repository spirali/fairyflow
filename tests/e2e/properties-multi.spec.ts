import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { echoCount, expectEcho, field, run, selectInTree, start, undo, value } from "./support/panel";

// Quickstart §5 (User Story 5): align and distribute a multi-selection.

const strip = (page: Page) => page.getByTestId("multi-strip");

async function three(page: Page) {
  await run(page, "a = Rect(x=0, y=50, w=100, h=100)\nb = Rect(x=300, y=200, w=100, h=100)\nc = Rect(x=900, y=120, w=100, h=100)");
  await selectInTree(page, "rect1", "rect2", "rect3");
  await expect(strip(page)).toBeVisible();
}

test("align top and distribute horizontally, one undo step each", async ({ page }) => {
  const editor = await start(page);
  await three(page);
  const before = await echoCount(page);
  await strip(page).getByTestId("strip-top").click();
  await expectEcho(page, 'scene.pick("rect1", "rect2", "rect3").align("top")');
  await expect(await value(page, "(a.y, b.y, c.y)")).toHaveText("(50, 50, 50)");
  await strip(page).getByTestId("strip-gap").fill("20");
  await strip(page).getByTestId("strip-distribute_h").click();
  await expectEcho(page, 'scene.pick("rect1", "rect2", "rect3").distribute_h(20)');
  await expect(await value(page, "(a.x, b.x, c.x)")).toHaveText("(0, 120, 240)");
  expect(await echoCount(page)).toBe(before + 2);
  await undo(page);
  await expect(await value(page, "(a.x, b.x, c.x)")).toHaveText("(0, 300, 900)");
  await editor.stop();
});

test("center on slide with and without keeping relations", async ({ page }) => {
  const editor = await start(page);
  await three(page);
  await strip(page).getByTestId("strip-keep").uncheck();
  await strip(page).getByTestId("strip-center_on_slide").click();
  await expectEcho(page, 'scene.pick("rect1", "rect2", "rect3").center_on_slide()');
  await expect(await value(page, "a.offset")).toHaveText("None");
  await strip(page).getByTestId("strip-keep").check();
  await strip(page).getByTestId("strip-center_on_slide").click();
  await expectEcho(page, 'scene.pick("rect1", "rect2", "rect3").center_on_slide(keep=True)');
  await expect(await value(page, "a.offset is not None")).toHaveText("True");
  await editor.stop();
});

test("buttons that cannot work are disabled with the reason", async ({ page }) => {
  const editor = await start(page);
  await run(page, "col = Column(Rect(w=50, h=50), Rect(w=50, h=50))\na = Rect(x=0, y=0)\nb = Rect(x=300, y=0)");
  await selectInTree(page, "rect3", "rect4");
  const distribute = strip(page).getByTestId("strip-distribute_h");
  await expect(distribute).toHaveAttribute("aria-disabled", "true");
  await distribute.hover({ force: true });
  await expect(page.getByTestId("strip-distribute_h-tooltip").first()).toContainText("select at least 3 elements");

  // A child of the column in the selection disables every button.
  await run(page, "scene.pick('rect1', 'rect3', 'rect4').select()");
  await expect(strip(page).getByTestId("strip-top")).toHaveAttribute("aria-disabled", "true");
  const before = await echoCount(page);
  await strip(page).getByTestId("strip-top").click({ force: true });
  await expect(strip(page).getByTestId("strip-top")).toHaveAttribute("data-reason", "rect1 is placed by column1");
  expect(await echoCount(page)).toBe(before);
  await editor.stop();
});

test("a shared value shows mixed and sets every element", async ({ page }) => {
  const editor = await start(page);
  await three(page);
  await run(page, "b.opacity = 0.5");
  await selectInTree(page, "rect1", "rect2", "rect3");
  await expect(field(page, "opacity")).toHaveAttribute("placeholder", "mixed");
  await field(page, "opacity").click();
  await field(page, "opacity").pressSequentially("0.3");
  await field(page, "opacity").press("Enter");
  await expectEcho(page, 'scene.pick("rect1", "rect2", "rect3").opacity = 0.3');
  await expect(await value(page, "(a.opacity, b.opacity, c.opacity)")).toHaveText("(0.3, 0.3, 0.3)");
  await editor.stop();
});
