import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import {
  BACKGROUND,
  drag,
  elementRow,
  expectFiles,
  expectPixel,
  launch,
  open,
  sceneNames,
  sceneRow,
  snapshot,
  tempProject,
  readScene,
  tryReadScene,
  waitForSceneSize,
} from "./support/editor";

async function focusScenes(page: Page, name: string) {
  await sceneRow(page, name).click();
  await expect(sceneRow(page, name)).toHaveAttribute("data-current", "true");
}

async function nameNew(page: Page, name: string) {
  const field = page.getByLabel("Name", { exact: true });
  await field.fill(name);
  await field.press("Enter");
  await expect(sceneRow(page, name)).toBeVisible();
}

test("a new scene goes after the selected one and opens a rename", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await focusScenes(page, "scene-1");
  await page.keyboard.press("Control+n");
  await nameNew(page, "last");
  await focusScenes(page, "scene-1");
  await page.getByLabel("New scene").click();
  await nameNew(page, "between");
  expect(await sceneNames(page)).toEqual(["scene-1", "between", "last"]);
  await editor.stop();
});

test("editing a duplicate leaves the original unchanged", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [100, 100], [300, 300]);
  await focusScenes(page, "scene-1");
  await page.keyboard.press("Control+d");
  await nameNew(page, "copy");
  await page.keyboard.press("r");
  await drag(page, [500, 100], [700, 300]);
  await waitForSceneSize(editor.project, "copy", 2);
  expect(readScene(editor.project, "scene-1").elements).toHaveLength(1);
  expect(readScene(editor.project, "copy").id).not.toEqual(readScene(editor.project, "scene-1").id);
  await editor.stop();
});

test("scenes reorder by keyboard and by dragging, and stay ordered", async ({ page }) => {
  const project = tempProject();
  let editor = await launch(project);
  await open(page, editor);
  await page.keyboard.press("Control+n");
  await nameNew(page, "alpha");
  await page.keyboard.press("Control+n");
  await nameNew(page, "zulu");
  await focusScenes(page, "zulu");
  await page.keyboard.press("Alt+ArrowUp");
  await expect.poll(() => sceneNames(page)).toEqual(["scene-1", "zulu", "alpha"]);

  const row = sceneRow(page, "alpha");
  await row.dragTo(sceneRow(page, "scene-1"), { targetPosition: { x: 40, y: 2 } });
  await expect.poll(() => sceneNames(page)).toEqual(["alpha", "scene-1", "zulu"]);

  await page.waitForTimeout(500);
  await editor.stop();
  editor = await launch(project);
  await open(page, editor);
  expect(await sceneNames(page)).toEqual(["alpha", "scene-1", "zulu"]);
  await editor.stop();
});

test("deleting asks nothing and offers Undo; the last scene is refused", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("Control+n");
  await nameNew(page, "extra");
  await focusScenes(page, "extra");
  await page.keyboard.press("Delete");
  await expect(sceneRow(page, "extra")).toHaveCount(0);
  const toast = page.getByRole("status").filter({ hasText: "Scene deleted" });
  await toast.getByRole("button", { name: "Undo" }).click();
  await expect(sceneRow(page, "extra")).toBeVisible();

  await focusScenes(page, "extra");
  await page.keyboard.press("Delete");
  await expect(sceneRow(page, "extra")).toHaveCount(0);
  await focusScenes(page, "scene-1");
  await page.keyboard.press("Delete");
  await expect(page.getByRole("status").last()).toContainText("at least one scene");
  await expect(sceneRow(page, "scene-1")).toBeVisible();
  await editor.stop();
});

test("a renamed scene keeps its identity", async ({ page }) => {
  const project = tempProject();
  let editor = await launch(project);
  await open(page, editor);
  const id = readScene(project, "scene-1").id;
  await focusScenes(page, "scene-1");
  await page.keyboard.press("F2");
  await nameNew(page, "opening");
  await expect.poll(() => tryReadScene(project, "opening")?.id).toBe(id);
  await editor.stop();
  editor = await launch(project);
  await open(page, editor);
  expect(await sceneNames(page)).toEqual(["opening"]);
  expect(readScene(project, "opening").id).toBe(id);
  await editor.stop();
});

test("undo in another scene switches to it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("Control+n");
  await nameNew(page, "other");
  // The last edit happens in scene-1, and the author then moves to "other".
  await focusScenes(page, "scene-1");
  await page.keyboard.press("r");
  await drag(page, [100, 100], [300, 300]);
  await expect(elementRow(page, "rect1")).toBeVisible();
  await focusScenes(page, "other");
  await expectPixel(page, 200, 200, BACKGROUND);

  // Undoing it goes back to scene-1 to show the change.
  await page.keyboard.press("Control+z");
  await expect(sceneRow(page, "scene-1")).toHaveAttribute("data-current", "true");
  await expect(elementRow(page, "rect1")).toHaveCount(0);
  await expectPixel(page, 200, 200, BACKGROUND);
  await expect(sceneRow(page, "other")).toHaveCount(1);
  await editor.stop();
});

test("a restored scene returns with its identity and position", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("Control+n");
  await nameNew(page, "middle");
  await page.keyboard.press("Control+n");
  await nameNew(page, "last");
  await page.waitForTimeout(500);
  const id = readScene(editor.project, "middle").id;
  await focusScenes(page, "middle");
  await page.keyboard.press("Delete");
  await expect(sceneRow(page, "middle")).toHaveCount(0);
  await page.keyboard.press("Control+z");
  await expect.poll(() => sceneNames(page)).toEqual(["scene-1", "middle", "last"]);
  await expect.poll(() => tryReadScene(editor.project, "middle")?.id).toBe(id);
  await editor.stop();
});

test("undoing a mix of scene edits restores the files byte for byte", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  const before = snapshot(editor.project);
  let steps = 0;
  await page.keyboard.press("Control+n");
  steps++;
  await nameNew(page, "two");
  steps++;
  await focusScenes(page, "two");
  await page.keyboard.press("Alt+ArrowUp");
  steps++;
  await expect.poll(() => sceneNames(page)).toEqual(["two", "scene-1"]);
  await focusScenes(page, "scene-1");
  await page.keyboard.press("Delete");
  steps++;
  await expect(sceneRow(page, "scene-1")).toHaveCount(0);
  for (let i = 0; i < steps; i++) await page.keyboard.press("Control+z");
  await expectFiles(editor.project, before);
  await editor.stop();
});

test("a scene name already in use is refused next to its row", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await focusScenes(page, "scene-1");
  await page.keyboard.press("Control+n");
  await nameNew(page, "other");
  await focusScenes(page, "other");
  await page.keyboard.press("F2");
  const field = page.getByLabel("Name", { exact: true });
  await field.fill("scene-1");
  await field.press("Enter");
  const error = page.getByTestId("rename-error");
  await expect(error).toContainText("already used");
  await expect(page.getByRole("status")).toHaveCount(0);
  await expect(page.getByLabel("Name", { exact: true })).toBeFocused();
  await expect(page.getByLabel("Name", { exact: true })).toHaveValue("scene-1");
  await page.keyboard.press("Escape");
  await expect(error).toHaveCount(0);
  await expect(sceneRow(page, "other")).toBeVisible();
  await editor.stop();
});
