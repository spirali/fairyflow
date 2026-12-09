import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { drag, elementRow, pixel, screen } from "./support/editor";
import { chooseTool } from "./support/tools";
import { expectEcho, run, selectInTree, showTab, start, typeInRow } from "./support/panel";

// Feature 036, User Story 1: a zoom group from the panel.

const fold = (page: Page) => page.getByTestId("fold-zoom");
const header = (page: Page) => page.getByTestId("fold-zoom-header");

// A 400×200 box at (100, 100). Its rectangle sits at the centre; a small square in its top-left
// corner is pushed out of the box when the group zooms 2× about the centre.
const SCENE =
  "a = Rect(x=150, y=75, w=100, h=50, fill='#ff0000')\n" +
  "b = Rect(x=0, y=0, w=40, h=40, fill='#00ff00')\n" +
  "zoom1 = Group(a, b, w=400, h=200)\n" +
  "zoom1.place(100, 100)";

async function zoomGroup(page: Page) {
  await run(page, SCENE);
  await selectInTree(page, "group1");
  await showTab(page, "layout");
}

async function doubleClick(page: Page, x: number, y: number) {
  const at = await screen(page, x, y);
  await page.mouse.dblclick(at.x, at.y);
}

test("a plain group folds its zoom; setting it zooms the canvas and keeps the section open", async ({ page }) => {
  const editor = await start(page);
  await zoomGroup(page);
  await expect(header(page)).toHaveText("Zoom · 1×");
  await expect(header(page)).toHaveAttribute("aria-expanded", "false");
  await expect(fold(page).locator('[data-member="zoom"]')).toHaveCount(0);

  // Before the zoom, (210, 160) is in the group's empty area.
  const before = await pixel(page, 210, 160);
  await header(page).click();
  await typeInRow(page, "zoom", "2");
  await expectEcho(page, "group1.zoom = 2");
  await expect.poll(() => pixel(page, 210, 160)).not.toEqual(before);
  await expect(header(page)).toHaveText("Zoom · 2×");

  // Another selection and back: a zoomed group opens its section by default.
  await selectInTree(page, "rect1");
  await selectInTree(page, "group1");
  await showTab(page, "layout");
  await expect(header(page)).toHaveAttribute("aria-expanded", "true");
  await editor.stop();
});

test("a zoomed child is picked where it is drawn, and not where the box cuts it", async ({ page }) => {
  const editor = await start(page);
  await zoomGroup(page);
  await run(page, "zoom1.zoom = 2");
  // The rectangle now spans (200, 150)–(400, 250) on the slide.
  await doubleClick(page, 210, 160);
  await expect(elementRow(page, "rect1")).toHaveAttribute("data-selected", "true");
  // Moved to (300, 100), the square is drawn at (100, 0)–(180, 80), outside the box.
  await run(page, "zoom1.zoom_clip = True\nzoom1.place(300, 100)");
  await doubleClick(page, 140, 40);
  await expect(elementRow(page, "rect2")).not.toHaveAttribute("data-selected", "true");
  await editor.stop();
});

// Feature 036, User Story 3: the slide camera from the tree and the panel.

async function selectSlide(page: Page) {
  await page.getByTestId("slide-button").click();
  await expect(page.getByTestId("slide-button")).toHaveAttribute("aria-pressed", "true");
}

test("the slide button opens the Camera and Variables tabs, Variables first; Esc shows the hint", async ({ page }) => {
  const editor = await start(page);
  await selectSlide(page);
  const tabs = page.getByTestId("panel-tabs").locator("[data-tab]");
  await expect(tabs).toHaveText(["Camera", "Variables"]);
  await expect(page.getByTestId("properties-panel")).toHaveAttribute("data-tab", "variables");

  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("panel-header")).toHaveCount(0);
  await page.getByTestId("slide-button").click();
  await expect(page.getByTestId("panel-tabs")).toBeVisible();
  await editor.stop();
});

test("zoom 2 in the Camera tab echoes scene.zoom = 2 and zooms the canvas", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Rect(x=1000, y=600, w=100, h=100, fill='#ff0000')");
  await selectSlide(page);
  await showTab(page, "camera");
  const before = await pixel(page, 1050, 650);
  await typeInRow(page, "zoom", "2");
  await expectEcho(page, "scene.zoom = 2");
  // The rectangle's corner is drawn farther from the centre.
  await expect.poll(() => pixel(page, 1050, 650)).not.toEqual(before);
  await editor.stop();
});

test("the camera's keys lead the timeline's rows", async ({ page }) => {
  const editor = await start(page);
  await run(page, "slide.vars.progress = 0\nscene.key(zoom=1, at=0)\nscene.key(zoom=2, at=1)");
  await expect(page.locator('[data-track="slide0.zoom"]')).toBeVisible();
  await expect(page.locator("[data-track-header]").first()).toHaveAttribute("data-track-header", "slide0");
  await editor.stop();
});

test("a rectangle drawn on the zoomed slide lands under the pointer", async ({ page }) => {
  const editor = await start(page);
  await run(page, "scene.zoom = 2");
  await chooseTool(page, "r");
  await drag(page, [1000, 600], [1200, 700]);
  // Screen (1000, 600) is 40 px right and 60 px below the centre: half that on the content.
  await expectEcho(page, "Rect(x=980, y=570, w=100, h=50)");
  await editor.stop();
});

// Feature 036, User Story 4: the flat view and the camera frame.

const toggle = (page: Page) => page.getByTestId("view-mode-toggle");

// A 400×200 box at (100, 100) zoomed 2× about its centre: as played it shows content (100, 50)–
// (300, 150), and the flat view draws that frame from (200, 150) to (400, 250).
const FLAT_SCENE =
  "a = Rect(x=150, y=75, w=100, h=50, fill='#ff0000')\n" +
  "zoom1 = Group(a, w=400, h=200)\n" +
  "zoom1.place(100, 100)\n" +
  "zoom1.zoom = 2";

async function flatGroup(page: Page) {
  await run(page, FLAT_SCENE);
  await selectInTree(page, "group1");
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("z");
  await expect(toggle(page)).toHaveAttribute("data-mode", "flat");
}

test("Z toggles the flat view and the toggle reflects it", async ({ page }) => {
  const editor = await start(page);
  await run(page, FLAT_SCENE);
  await expect(toggle(page)).toHaveAttribute("data-mode", "as_played");
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("z");
  await expect(toggle(page)).toHaveAttribute("data-mode", "flat");
  await toggle(page).locator('[data-view-mode="as_played"]').click();
  await expect(toggle(page)).toHaveAttribute("data-mode", "as_played");
  await editor.stop();
});

test("the frame shows for a selected zoom group, and Z returns to as played", async ({ page }) => {
  const editor = await start(page);
  await flatGroup(page);
  await expect(page.getByTestId("camera-frame")).toBeVisible();
  await expect(page.getByTestId("camera-label")).toHaveText("2×");
  await page.keyboard.press("z");
  await expect(toggle(page)).toHaveAttribute("data-mode", "as_played");
  await expect(page.getByTestId("camera-frame")).toHaveCount(0);
  await editor.stop();
});

test("with Rec on, a border drag keys the focus", async ({ page }) => {
  const editor = await start(page);
  await flatGroup(page);
  await page.getByTestId("record").click();
  const from = await screen(page, 300, 150);
  const to = await screen(page, 340, 170);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 4 });
  await page.mouse.up();
  await expectEcho(page, "group1.key(focus=(240, 120))");
  await editor.stop();
});

test("a handle drag changes the label's zoom", async ({ page }) => {
  const editor = await start(page);
  await flatGroup(page);
  const handle = page.getByTestId("camera-handle");
  const box = (await handle.boundingBox())!;
  const start_ = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  // Twice the frame's size on screen is 400×200 slide pixels: a zoom of 1.
  const scale = (await page.getByTestId("slide").boundingBox())!.width / 1920;
  await page.mouse.move(start_.x, start_.y);
  await page.mouse.down();
  await page.mouse.move(start_.x + 200 * scale, start_.y + 100 * scale, { steps: 4 });
  await page.mouse.up();
  await expect(page.getByTestId("camera-label")).toHaveText("1×");
  await editor.stop();
});
