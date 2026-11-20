import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { start } from "./support/panel";

// Feature 015, US9: panels resize by dragging their edges, sizes are kept per browser, and a
// double-click restores the default (FR-035, FR-036).

async function width(page: Page, testId: string): Promise<number> {
  return (await page.getByTestId(testId).boundingBox())!.width;
}

async function dragEdge(page: Page, edge: string, dx: number, dy = 0) {
  const box = (await page.getByTestId(`edge-${edge}`).boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx / 2, y + dy / 2, { steps: 4 });
  await page.mouse.move(x + dx, y + dy, { steps: 4 });
  await page.mouse.up();
}

test("the properties panel is resized, kept across reloads and reset by double-click", async ({ page }) => {
  await start(page);
  const before = await width(page, "properties-panel");
  await dragEdge(page, "properties", -100);
  await expect.poll(() => width(page, "properties-panel")).toBeGreaterThan(before + 80);
  const resized = await width(page, "properties-panel");

  await page.reload();
  await expect(page.getByTestId("properties-panel")).toBeVisible();
  await expect.poll(() => width(page, "properties-panel")).toBeCloseTo(resized, -1);

  await dragEdge(page, "properties", -2000);
  await expect.poll(() => width(page, "properties-panel")).toBeLessThanOrEqual(521);

  const edge = (await page.getByTestId("edge-properties").boundingBox())!;
  await page.mouse.dblclick(edge.x + edge.width / 2, edge.y + edge.height / 2);
  await expect.poll(() => width(page, "properties-panel")).toBeCloseTo(before, -1);

  // The canvas follows its area.
  const canvas = page.getByTestId("slide-canvas");
  await expect.poll(async () => (await canvas.boundingBox())!.width).toBeGreaterThan(200);
});

test("panels stay at their minimums when the window shrinks", async ({ page }) => {
  await start(page);
  await page.setViewportSize({ width: 900, height: 600 });
  await expect.poll(() => width(page, "properties-panel")).toBeGreaterThanOrEqual(219);
});

// Feature 020, US3: the Scenes list and the Elements tree share a resizable edge.
const scenesHeight = async (page: Page) =>
  (await page.locator('[data-docs-region="scenes"]').boundingBox())!.height;
const elementsHeight = async (page: Page) =>
  (await page.locator('[data-docs-region="tree"]').boundingBox())!.height;

test("the scenes edge is resized, kept across reloads and reset by double-click", async ({ page }) => {
  await start(page);
  const before = await scenesHeight(page);
  const elementsBefore = await elementsHeight(page);
  await dragEdge(page, "scenes", 0, 120);
  await expect.poll(() => scenesHeight(page)).toBeGreaterThan(before + 100);
  expect(await elementsHeight(page)).toBeLessThan(elementsBefore - 100);
  const resized = await scenesHeight(page);

  await page.reload();
  await expect(page.getByTestId("properties-panel")).toBeVisible();
  await expect.poll(() => scenesHeight(page)).toBeCloseTo(resized, -1);

  const edge = (await page.getByTestId("edge-scenes").boundingBox())!;
  await page.mouse.dblclick(edge.x + edge.width / 2, edge.y + edge.height / 2);
  await expect.poll(() => scenesHeight(page)).toBeCloseTo(before, -1);
});

test("the scenes and elements panels keep their minimum heights in a short window", async ({ page }) => {
  await start(page);
  await page.setViewportSize({ width: 1400, height: 500 });
  await expect.poll(() => scenesHeight(page)).toBeGreaterThanOrEqual(95);
  expect(await elementsHeight(page)).toBeGreaterThanOrEqual(119);
});
