import { expect } from "@playwright/test";
import { test } from "./support/test";
import { copyFileSync, existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { elementRow, launch, open, repoRoot, tempProject } from "./support/editor";
import { activeTool, chooseTool, dropFiles, lastEcho } from "./support/tools";

test.use({ viewport: { width: 1600, height: 1000 } });

const fixture = (name: string) => join(repoRoot, "tests/fixtures/content", name);

function projectWithAssets(): string {
  const project = tempProject();
  mkdirSync(join(project, "assets"), { recursive: true });
  copyFileSync(fixture("gradient.png"), join(project, "assets/gradient.png"));
  copyFileSync(fixture("drawing.kra"), join(project, "assets/drawing.kra"));
  return project;
}

test("the dialog lists assets with previews and places the chosen one at once (US3)", async ({ page }) => {
  const project = projectWithAssets();
  const editor = await launch(project);
  await open(page, editor);
  await chooseTool(page, "i");
  const dialog = page.getByTestId("image-dialog");
  await expect(dialog).toBeVisible();
  await expect(dialog.locator("[data-asset]")).toHaveCount(2);
  await expect(page.getByTestId("asset-preview").locator("img")).toBeVisible();
  await page.getByLabel("Filter assets").fill("grad");
  await expect(dialog.locator("[data-asset]")).toHaveCount(1);
  await page.getByRole("button", { name: "Place" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(elementRow(page, "img1")).toBeVisible();
  // Centered on the slide at its own size: no w= or h=.
  await expect.poll(() => lastEcho(page)).toMatch(/^Image\("assets\/gradient\.png", x=-?\d+, y=-?\d+\)$/);
  expect(await activeTool(page)).toBe("select");

  await chooseTool(page, "i");
  await dialog.locator('[data-asset="assets/drawing.kra"]').dblclick();
  await expect(elementRow(page, "img2")).toBeVisible();
  await expect.poll(() => lastEcho(page)).toMatch(/^Image\("assets\/drawing\.kra", x=-?\d+, y=-?\d+\)$/);
  expect(await activeTool(page)).toBe("select");
  await editor.stop();
});

test("a bad typed path keeps the dialog open; Cancel creates nothing", async ({ page }) => {
  const editor = await launch(projectWithAssets());
  await open(page, editor);
  await chooseTool(page, "i");
  const field = page.getByLabel("Path to a file elsewhere");
  await field.fill("/nonexistent.png");
  await field.press("Enter");
  await expect(page.getByTestId("image-dialog-error")).toContainText("does not exist");
  await expect(page.getByTestId("image-dialog")).toBeVisible();
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByTestId("image-dialog")).toHaveCount(0);
  expect(await activeTool(page)).toBe("select");
  await expect(page.locator("[data-element-row]")).toHaveCount(0);
  await editor.stop();
});

test("dropped files are copied without overwriting; undo keeps them; Import… adds files", async ({ page }) => {
  const project = tempProject();
  const editor = await launch(project);
  await open(page, editor);
  const dir = join(tmpdir(), `fairyflow-drop-${Date.now()}`);
  mkdirSync(dir, { recursive: true });
  const logo = join(dir, "logo.png");
  copyFileSync(fixture("gradient.png"), logo);
  const notes = join(dir, "notes.txt");
  writeFileSync(notes, "not an image");

  await dropFiles(page, [logo], [100, 100]);
  await expect(elementRow(page, "img1")).toBeVisible();
  await dropFiles(page, [logo], [100, 500]);
  await expect(elementRow(page, "img2")).toBeVisible();
  expect(existsSync(join(project, "assets/logo.png"))).toBe(true);
  expect(existsSync(join(project, "assets/logo2.png"))).toBe(true);
  // The drop point comes from screen pixels, so it is close to (100, 500).
  await expect.poll(() => lastEcho(page)).toMatch(/^Image\("assets\/logo2\.png", x=(9\d|10\d)/);
  await page.keyboard.press("Control+z");
  await expect(elementRow(page, "img2")).toHaveCount(0);
  expect(existsSync(join(project, "assets/logo2.png"))).toBe(true);

  await dropFiles(page, [notes], [600, 600]);
  await expect(page.getByText("notes.txt is not an image the editor can read")).toBeVisible();
  expect(existsSync(join(project, "assets/notes.txt"))).toBe(false);

  await chooseTool(page, "i");
  await page.getByTestId("import-input").setInputFiles(logo);
  await expect(page.locator('[data-asset="assets/logo3.png"]')).toHaveAttribute("aria-selected", "true");
  await editor.stop();
});
