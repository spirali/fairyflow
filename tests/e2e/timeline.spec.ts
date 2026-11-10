import { type Page, expect, test } from "@playwright/test";
import { elementRow } from "./support/editor";
import { focusCanvas, run, start, value } from "./support/timeline";

const readout = (page: Page) => page.getByTestId("timeline-readout");

async function animated(page: Page) {
  await start(page);
  await run(
    page,
    'r = Rect(x=100, y=100, w=100, h=100)\nr.key(x=100, at=0, ease="linear")\nr.key(x=900, at=1, ease="linear")\nr.key(opacity=0.2, at=0.5)',
  );
  await expect(readout(page)).toContainText("/ 030");
}

test("Space plays the segment and stops at its end", async ({ page }) => {
  await animated(page);
  await focusCanvas(page);
  await page.keyboard.press("Space");
  await expect(readout(page)).toHaveText("f 030 / 030", { timeout: 3000 });
  await expect(await value(page, "playhead.time")).toHaveText("1");
});

test("the ruler scrubs and the readout follows", async ({ page }) => {
  await animated(page);
  const box = (await page.getByTestId("timeline-ruler").boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + 5);
  await page.mouse.down();
  await page.mouse.up();
  await expect(readout(page)).toHaveText("f 015 / 030");
  await expect(page.getByTestId("timeline-seconds")).toHaveText("0.50s");
  await expect(await value(page, "r.x")).toHaveText("500");
});

test("every transport button and key moves the playhead", async ({ page }) => {
  await animated(page);
  await page.getByLabel("Segment start").click();
  await expect(readout(page)).toHaveText("f 000 / 030");
  await page.getByLabel("Forward one frame").click();
  await expect(readout(page)).toHaveText("f 001 / 030");
  await page.getByLabel("Back one frame").click();
  await expect(readout(page)).toHaveText("f 000 / 030");
  await page.getByLabel("Next keyframe").click();
  await expect(readout(page)).toHaveText("f 015 / 030");
  await page.getByLabel("Previous keyframe").click();
  await expect(readout(page)).toHaveText("f 000 / 030");
  await page.getByLabel("Segment end").click();
  await expect(readout(page)).toHaveText("f 030 / 030");

  await focusCanvas(page);
  await page.keyboard.press("Home");
  await expect(readout(page)).toHaveText("f 000 / 030");
  await page.keyboard.press(".");
  await expect(readout(page)).toHaveText("f 001 / 030");
  await page.keyboard.press(",");
  await expect(readout(page)).toHaveText("f 000 / 030");
  await page.keyboard.press("Shift+.");
  await expect(readout(page)).toHaveText("f 010 / 030");
  await page.keyboard.press("Shift+,");
  await expect(readout(page)).toHaveText("f 000 / 030");
  await page.keyboard.press("]");
  await expect(readout(page)).toHaveText("f 015 / 030");
  await page.keyboard.press("[");
  await expect(readout(page)).toHaveText("f 000 / 030");
  await page.keyboard.press("End");
  await expect(readout(page)).toHaveText("f 030 / 030");
});

test("Right plays forward and Left plays back", async ({ page }) => {
  await animated(page);
  await focusCanvas(page);
  await page.keyboard.press("Home");
  await page.keyboard.press("ArrowRight");
  await expect(readout(page)).toHaveText("f 030 / 030", { timeout: 3000 });
  await page.keyboard.press("ArrowLeft");
  await expect(readout(page)).toHaveText("f 000 / 030", { timeout: 3000 });
});

test("tracks show a row per animated property, for the selection or everything", async ({
  page,
}) => {
  await animated(page);
  await run(page, 'other = Rect(x=0, y=500)\nother.key(y=500, at=0)');
  await expect(page.locator("[data-track]")).toHaveCount(3);
  await expect(page.locator('[data-track="rect1.x"]')).toContainText("rect1 · x");
  await expect(page.locator('[data-track="rect1.x"] [data-key]')).toHaveCount(2);
  await elementRow(page, "rect2").click();
  await expect(page.locator("[data-track]")).toHaveCount(1);
  await expect(page.locator('[data-track="rect2.y"]')).toBeVisible();
});

test("clicking a marker moves the playhead, and a marker cannot be dragged", async ({ page }) => {
  await animated(page);
  await page.locator('[data-track="rect1.opacity"] [data-key]').click();
  await expect(readout(page)).toHaveText("f 015 / 030");
  const marker = page.locator('[data-track="rect1.x"] [data-key="1000"]');
  const box = (await marker.boundingBox())!;
  await page.mouse.move(box.x + 4, box.y + 4);
  await page.mouse.down();
  await page.mouse.move(box.x - 150, box.y + 4, { steps: 5 });
  await page.mouse.up();
  await expect(await value(page, "r.keys('x')[1][1]")).toHaveText("1.0");
});

test("a keyframe at the end of the segment is fully visible", async ({ page }) => {
  await animated(page);
  const marker = (await page.locator('[data-track="rect1.x"] [data-key="1000"]').boundingBox())!;
  const panel = (await page.locator('[data-panel="Timeline"]').boundingBox())!;
  expect(marker.x + marker.width).toBeLessThanOrEqual(panel.x + panel.width);
  const rotation = await page
    .locator('[data-track="rect1.x"] [data-key="1000"]')
    .evaluate((el) => getComputedStyle(el).transform);
  // A diamond, not a square: a 45 degree turn has equal, non-zero matrix terms.
  const [a, b] = rotation.match(/-?[\d.]+/g)!.map(Number);
  expect(Math.abs(a - b)).toBeLessThan(0.01);
});

test("an empty segment says so", async ({ page }) => {
  await start(page);
  await expect(page.getByText("No keyframes in this segment")).toBeVisible();
});
