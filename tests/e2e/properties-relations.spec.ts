import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { screen } from "./support/editor";
import { echoCount, expectEcho, run, selectInTree, showTab, start, undo, value } from "./support/panel";

// Quickstart §3 (User Story 3): a relation's expression, the popover, Pick, bake.

const popover = (page: Page) => page.getByTestId("relation-popover");

async function related(page: Page) {
  await run(page, "box = Rect(x=100, y=100)\nother = Rect(x=600, y=400)\nlabel = Text('Hi')\nlabel.left = box.right + (10, 0)");
  await selectInTree(page, "text1");
  // A text opens on its Text tab (feature 012); its position is in the Position tab.
  await showTab(page, "position");
  await expect(page.getByTestId("relation-position")).toContainText("rect1.right + (10, 0)");
  await page.getByTestId("relation-position").click();
  await expect(popover(page)).toBeVisible();
}

async function clickSlide(page: Page, x: number, y: number) {
  const at = await screen(page, x, y);
  await page.mouse.click(at.x, at.y);
}

test("the popover changes the anchor and the offset, each in one undo step", async ({ page }) => {
  const editor = await start(page);
  await related(page);
  await popover(page).locator('[data-anchor="bottom"]').click();
  await expectEcho(page, "text1.left = rect1.bottom + (10, 0)");
  const dx = popover(page).getByTestId("relation-offset-dx");
  await dx.click();
  await dx.press("Control+a");
  await dx.pressSequentially("40");
  await dx.press("Enter");
  await expectEcho(page, "text1.offset = (40, 0)");
  await undo(page);
  await expect(await value(page, "label.offset")).toHaveText("(10, 0)");
  await editor.stop();
});

test("Pick takes the reference from the canvas, a tagged range or the tree", async ({ page }) => {
  const editor = await start(page);
  await run(page, 'code = Code("x = 1\\nreturn «ret:x»", "python", x=100, y=700)');
  await related(page);
  // Reading a value in the console closes the popover, so it opens again after.
  const x = await (await value(page, "label.x")).textContent();
  await page.getByTestId("relation-position").click();
  await popover(page).getByTestId("relation-pick").click();
  await clickSlide(page, 650, 450);
  // A new reference keeps the label where it is: only the offset is recomputed.
  await expect.poll(async () => (await echoes(page)).at(-1) ?? "").toMatch(/^text1\.left = rect2\.right \+ \(/);
  await popover(page).getByRole("button", { name: "Close" }).click();
  await expect(await value(page, "label.x")).toHaveText(x ?? "");
  await page.getByTestId("relation-position").click();

  await popover(page).getByTestId("relation-pick").click();
  await page.locator('[data-element-row="rect1"]').click();
  await expectEcho(page, "text1.left = rect1.right + (10, 0)");

  // A code line: the first line of the code element.
  await popover(page).getByTestId("relation-pick").click();
  await clickSlide(page, 130, 720);
  await expect.poll(async () => (await echoes(page)).at(-1) ?? "").toMatch(/text1\.left = code1\.(line\(1\)|tag\("ret"\))\.right/);
  await editor.stop();
});

async function echoes(page: Page) {
  return page
    .getByTestId("console-log")
    .locator('[data-kind="echo"]')
    .allTextContents()
    .then((lines) => lines.map((l) => l.replace(/^# /, "")));
}

test("a raw expression applies, and one that is not valid changes nothing", async ({ page }) => {
  const editor = await start(page);
  await related(page);
  const expr = popover(page).getByTestId("relation-expression");
  await expr.click();
  await expr.press("Control+a");
  await expr.pressSequentially("rect2.top + (0, -20)");
  await expr.press("Enter");
  await expectEcho(page, "text1.left = rect2.top + (0, -20)");
  const before = await echoCount(page);
  await expr.click();
  await expr.press("Control+a");
  await expr.pressSequentially("nothing9.right");
  await expr.press("Enter");
  await expect(popover(page).getByTestId("field-error").first()).toBeVisible();
  expect(await echoCount(page)).toBe(before);
  await editor.stop();
});

test("Bake makes the position absolute and closes the popover; Go to ref selects", async ({ page }) => {
  const editor = await start(page);
  await related(page);
  await popover(page).getByTestId("relation-go-to-ref").click();
  await expect(page.getByTestId("panel-title")).toHaveText("rect1");
  await selectInTree(page, "text1");
  await showTab(page, "position");
  await page.getByTestId("relation-position").click();
  await popover(page).getByTestId("relation-bake").click();
  await expect(popover(page)).toBeHidden();
  await expect.poll(async () => (await echoes(page)).at(-1) ?? "").toMatch(/^text1\.place\(/);
  await expect(page.getByTestId("relation-position")).toHaveCount(0);
  await editor.stop();
});

test("make relative opens the popover picking, and keeps the element in place", async ({ page }) => {
  const editor = await start(page);
  await run(page, "box = Rect(x=100, y=100)\nr = Rect(x=600, y=400)");
  await selectInTree(page, "rect2");
  const x = await (await value(page, "r.x")).textContent();
  await page.getByTestId("make-relative").click();
  await expect(popover(page).getByTestId("relation-pick")).toHaveAttribute("aria-pressed", "true");
  await page.locator('[data-element-row="rect1"]').click();
  await expect.poll(async () => (await echoes(page)).at(-1) ?? "").toMatch(/^rect2\.top_left = rect1\.center/);
  await expect(await value(page, "r.x")).toHaveText(x ?? "");
  await editor.stop();
});

// Feature 012, User Story 3: Pick fills the reference and keeps the popover and the selection.

test("make relative with Pick on the canvas keeps the popover open and the element selected", async ({ page }) => {
  const editor = await start(page);
  await run(page, "box = Rect(x=100, y=100)\nr = Rect(x=600, y=400)");
  await selectInTree(page, "rect2");
  await page.getByTestId("make-relative").click();
  await expect(popover(page).getByTestId("relation-pick")).toHaveAttribute("aria-pressed", "true");
  await clickSlide(page, 150, 150);
  await expect.poll(async () => (await echoes(page)).at(-1) ?? "").toMatch(/^rect2\.top_left = rect1\.center/);
  await expect(popover(page)).toBeVisible();
  await expect(popover(page).getByTestId("relation-reference")).toContainText("rect1");
  await expect(page.getByTestId("panel-title")).toHaveText("rect2");
  // The anchor can be chosen next, in the same popover.
  await popover(page).locator('[data-anchor="right"]').click();
  await expect.poll(async () => (await echoes(page)).at(-1) ?? "").toMatch(/^rect2\.top_left = rect1\.right/);
  await editor.stop();
});

test("Escape while picking stops picking and keeps the popover; picking itself is refused", async ({ page }) => {
  const editor = await start(page);
  await run(page, "box = Rect(x=100, y=100)\nr = Rect(x=600, y=400)");
  await selectInTree(page, "rect2");
  await page.getByTestId("make-relative").click();
  await expect(popover(page).getByTestId("relation-pick")).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("Escape");
  await expect(popover(page).getByTestId("relation-pick")).toHaveAttribute("aria-pressed", "false");
  await expect(popover(page)).toBeVisible();

  const before = await echoCount(page);
  await popover(page).getByTestId("relation-pick").click();
  await clickSlide(page, 650, 450);
  await expect(popover(page).getByTestId("pick-error")).toHaveText("An element cannot be relative to itself.");
  expect(await echoCount(page)).toBe(before);
  await expect(popover(page)).toBeVisible();
  await editor.stop();
});

test("while picking the popover says so, and an empty part of the slide picks the slide", async ({ page }) => {
  const editor = await start(page);
  await run(page, "box = Rect(x=100, y=100)\nr = Rect(x=600, y=400)");
  await selectInTree(page, "rect2");
  await page.getByTestId("make-relative").click();
  await expect(popover(page).getByTestId("pick-hint")).toBeVisible();
  await expect(popover(page).getByTestId("relation-pick")).toHaveText("Cancel");
  await clickSlide(page, 1500, 900);
  await expect.poll(async () => (await echoes(page)).at(-1) ?? "").toMatch(/^rect2\.top_left = slide\.center/);
  await expect(popover(page).getByTestId("pick-hint")).toHaveCount(0);
  await expect(popover(page).getByTestId("relation-pick")).toContainText("Pick");
  await editor.stop();
});
