import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { launch, open } from "./support/editor";

test.use({ viewport: { width: 1440, height: 900 } });

// The console's size before this layout, at 1440×900: (1440 - 280) / 2.55 wide, 234 tall.
const PREVIOUS_WIDTH = 1160 / 2.55;
const PREVIOUS_HEIGHT = 234;

const box = async (page: Page, selector: string) => (await page.locator(selector).boundingBox())!;
const CONSOLE = "[data-testid=console]";
const TIMELINE = '[data-panel="Timeline"]';
const SEGMENTS = '[data-panel="Segments"]';

test("the console is left of the timeline and taller than before", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  const console_ = await box(page, CONSOLE);
  const timeline = await box(page, TIMELINE);
  expect(console_.x + console_.width).toBeLessThanOrEqual(timeline.x + 1);
  expect(console_.height).toBeGreaterThanOrEqual(PREVIOUS_HEIGHT + 60);
  expect(Math.abs(console_.width - PREVIOUS_WIDTH) / PREVIOUS_WIDTH).toBeLessThan(0.01);
  await editor.stop();
});

test("the segment strip sits directly above the timeline at its width", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  const segments = await box(page, SEGMENTS);
  const timeline = await box(page, TIMELINE);
  expect(Math.abs(segments.x - timeline.x)).toBeLessThan(1);
  expect(Math.abs(segments.width - timeline.width)).toBeLessThan(1);
  expect(segments.y + segments.height).toBeLessThanOrEqual(timeline.y + 1);
  await editor.stop();
});

test("the proportions hold when the window changes size", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.setViewportSize({ width: 1800, height: 1000 });
  await expect
    .poll(async () => (await box(page, CONSOLE)).width)
    .toBeGreaterThan(PREVIOUS_WIDTH + 50);
  const console_ = await box(page, CONSOLE);
  const timeline = await box(page, TIMELINE);
  const dockWidth = console_.width + timeline.width;
  expect(Math.abs(console_.width / dockWidth - 1 / 2.55)).toBeLessThan(0.01);
  await editor.stop();
});
