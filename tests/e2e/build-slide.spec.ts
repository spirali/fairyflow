import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./support/test";
import {
  BACKGROUND,
  FILL,
  click,
  drag,
  elementRow,
  expectPixel,
  launch,
  open,
  overlay,
  pixel,
  readScene,
  sceneNames,
  tempProject,
  waitForSceneSize,
} from "./support/editor";

test("a new project starts with one empty scene at the default size", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  expect(await sceneNames(page)).toEqual(["scene-1"]);
  expect(existsSync(join(editor.project, "project.toml"))).toBe(true);
  expect(readFileSync(join(editor.project, "project.toml"), "utf8")).toContain("[1920, 1080]");
  await expectPixel(page, 960, 540, BACKGROUND);
  await editor.stop();
});

test("the rectangle tool draws a selected rectangle with an automatic ID", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [200, 200], [600, 500]);
  await expect(elementRow(page, "rect1")).toBeVisible();
  await expect(overlay(page, "rect1")).toHaveAttribute("x", "200");
  await expectPixel(page, 400, 350, FILL);
  await editor.stop();
});

test("clicking selects and shows an outline; empty slide clears it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [200, 200], [600, 500]);
  await page.keyboard.press("v");
  await click(page, 1400, 900);
  await expect(overlay(page, "rect1")).toHaveCount(0);
  await click(page, 400, 350);
  await expect(overlay(page, "rect1")).toHaveCount(1);
  await editor.stop();
});

test("dragging moves every selected rectangle and follows the pointer", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await page.keyboard.press("r"); // again: locked for several rectangles
  await drag(page, [100, 100], [300, 300]);
  await drag(page, [500, 100], [700, 300]);
  await page.keyboard.press("v");
  await click(page, 200, 200);
  await click(page, 600, 200, ["Shift"]);
  await expect(overlay(page, "rect1")).toHaveCount(1);
  await expect(overlay(page, "rect2")).toHaveCount(1);

  await drag(page, [200, 200], [200, 600]);
  await expectPixel(page, 200, 200, BACKGROUND);
  await expectPixel(page, 600, 200, BACKGROUND);
  await expectPixel(page, 200, 600, FILL);
  await expectPixel(page, 600, 600, FILL);
  await editor.stop();
});

test("the canvas shows the drag before the pointer is released", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [100, 100], [300, 300]);
  await page.keyboard.press("v");
  await click(page, 200, 200);
  const box = (await page.getByTestId("slide").boundingBox())!;
  const scale = box.width / 1920;
  await page.mouse.move(box.x + 200 * scale, box.y + 200 * scale);
  await page.mouse.down();
  await page.mouse.move(box.x + 1000 * scale, box.y + 800 * scale, { steps: 5 });
  await expectPixel(page, 1000, 800, FILL);
  await page.keyboard.press("Escape");
  await expectPixel(page, 1000, 800, BACKGROUND);
  await expectPixel(page, 200, 200, FILL);
  await page.mouse.up();
  await editor.stop();
});

test("Delete removes the selected rectangles", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [200, 200], [600, 500]);
  await page.keyboard.press("Delete");
  await expect(elementRow(page, "rect1")).toHaveCount(0);
  await expectPixel(page, 400, 350, BACKGROUND);
  await waitForSceneSize(editor.project, "scene-1", 0);
  await editor.stop();
});

test("a project reopens exactly as it was left", async ({ page }) => {
  const project = tempProject();
  let editor = await launch(project);
  await open(page, editor);
  await page.keyboard.press("r");
  await page.keyboard.press("r"); // again: locked for several rectangles
  await drag(page, [200, 200], [600, 500]);
  await drag(page, [800, 200], [1000, 500]);
  await waitForSceneSize(project, "scene-1", 2);
  const before = await pixel(page, 900, 300);
  const saved = readScene(project, "scene-1");
  await editor.stop();

  editor = await launch(project);
  await open(page, editor);
  await expect(elementRow(page, "rect2")).toBeVisible();
  await expectPixel(page, 900, 300, before);
  expect(readScene(project, "scene-1")).toEqual(saved);
  await editor.stop();
});

test("every tool is available and the Properties panel is active", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  // Ten tools since feature 012 added the node tool. Present works since feature 013.
  await expect(page.locator("[data-tool]")).toHaveCount(10);
  await expect(page.locator('button[title="Not available yet"]')).toHaveCount(0);
  await expect(page.getByTestId("present-button")).toBeVisible();
  // Feature 009: the panel replaced the inactive placeholder.
  await expect(page.getByTestId("panel-hint")).toBeVisible();
  await editor.stop();
});
