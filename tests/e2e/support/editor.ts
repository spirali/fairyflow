import { expect, type Page } from "@playwright/test";
import { cpSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { type Editor, launch, repoRoot, tempProject } from "./launch";

export { launch, repoRoot, tempProject };

/** Opens the editor and waits until the first full frame is on screen. */
export async function open(page: Page, editor: Editor): Promise<void> {
  await page.goto(editor.url);
  await expect(page.locator("[data-scene-row]").first()).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(() => {
        const canvas = document.querySelector<HTMLCanvasElement>("[data-testid=slide-canvas]")!;
        return canvas.width > 300;
      }),
    )
    .toBe(true);
}

/** A project holding the 200-rectangle fixture scene. */
export function project200(): string {
  const root = tempProject();
  mkdirSync(join(root, "scenes"), { recursive: true });
  cpSync(join(repoRoot, "tests/fixtures/scene_200.json"), join(root, "scenes/many.json"));
  writeFileSync(
    join(root, "project.toml"),
    'schema_version = 9\nresolution = [1920, 1080]\nscenes = ["many"]\n',
  );
  return root;
}

/** The screen position of a point on the slide. */
export async function screen(page: Page, x: number, y: number) {
  const box = (await page.getByTestId("slide").boundingBox())!;
  const scale = box.width / 1920;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

export async function drag(page: Page, from: [number, number], to: [number, number]) {
  const start = await screen(page, ...from);
  const end = await screen(page, ...to);
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move((start.x + end.x) / 2, (start.y + end.y) / 2, { steps: 4 });
  await page.mouse.move(end.x, end.y, { steps: 4 });
  await page.mouse.up();
}

export async function click(page: Page, x: number, y: number, modifiers: string[] = []) {
  const at = await screen(page, x, y);
  for (const key of modifiers) await page.keyboard.down(key);
  await page.mouse.click(at.x, at.y);
  for (const key of modifiers) await page.keyboard.up(key);
}

/** The RGB value of the canvas at a slide position. */
export function pixel(page: Page, x: number, y: number): Promise<number[]> {
  return page.evaluate(
    ([px, py]) => {
      const canvas = document.querySelector<HTMLCanvasElement>("[data-testid=slide-canvas]")!;
      const scale = canvas.width / 1920;
      const data = canvas
        .getContext("2d")!
        .getImageData(Math.round(px * scale), Math.round(py * scale), 1, 1).data;
      return [data[0], data[1], data[2]];
    },
    [x, y],
  );
}

export const BACKGROUND = [0x14, 0x15, 0x1f];
export const FILL = [0x96, 0x8a, 0xe0];

export async function expectPixel(page: Page, x: number, y: number, rgb: number[]) {
  await expect.poll(() => pixel(page, x, y)).toEqual(rgb);
}

export function elementRow(page: Page, id: string) {
  return page.locator(`[data-element-row="${id}"]`);
}

export function sceneRow(page: Page, name: string) {
  return page.locator(`[data-scene-row="${name}"]`);
}

export function overlay(page: Page, id: string) {
  return page.locator(`[data-testid=selection-overlay] rect[data-element="${id}"]`);
}

export async function sceneNames(page: Page): Promise<(string | null)[]> {
  return page
    .locator("[data-scene-row]")
    .evaluateAll((rows) => rows.map((row) => row.getAttribute("data-scene-row")));
}

export function readScene(root: string, name: string) {
  return JSON.parse(readFileSync(join(root, `scenes/${name}.json`), "utf8"));
}

/** Like `readScene`, for polling: `null` until the file exists and parses. */
export function tryReadScene(root: string, name: string) {
  try {
    return readScene(root, name);
  } catch {
    return null;
  }
}

export async function waitForSceneSize(root: string, name: string, count: number) {
  await expect.poll(() => tryReadScene(root, name)?.elements.length).toBe(count);
}

export function snapshot(root: string): Record<string, string> {
  const files: Record<string, string> = {};
  const walk = (dir: string) => {
    for (const entry of readdirSync(dir)) {
      const path = join(dir, entry);
      if (statSync(path).isDirectory()) walk(path);
      else files[relative(root, path)] = readFileSync(path, "utf8");
    }
  };
  walk(root);
  return files;
}

export async function expectFiles(root: string, expected: Record<string, string>) {
  await expect.poll(() => snapshot(root), { timeout: 5000 }).toEqual(expected);
}

/** The element IDs of the tree's rows, top to bottom. */
export async function treeIds(page: Page): Promise<(string | null)[]> {
  return page
    .locator("[data-element-row]")
    .evaluateAll((rows) => rows.map((row) => row.getAttribute("data-element-row")));
}
