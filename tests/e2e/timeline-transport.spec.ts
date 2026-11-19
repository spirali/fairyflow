import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { run, start } from "./support/timeline";

const readout = (page: Page) => page.getByTestId("timeline-readout");
const seconds = (page: Page) => page.getByTestId("timeline-seconds");

async function transport(page: Page) {
  const back = page.getByLabel("Back one frame");
  const group = back.locator("xpath=..");
  return group.getByRole("button").all();
}

async function expectOneLine(page: Page) {
  const boxes: { x: number; y: number; width: number; height: number }[] = [];
  for (const button of await transport(page)) {
    const fits = await button.evaluate((node) => node.scrollWidth <= node.clientWidth);
    expect(fits, await button.innerText()).toBe(true);
    const box = (await button.boundingBox())!;
    expect(box.height).toBe(24);
    boxes.push(box);
  }
  for (let i = 1; i < boxes.length; i++) {
    expect(boxes[i].x, `button ${i} starts after button ${i - 1}`).toBeGreaterThanOrEqual(
      boxes[i - 1].x + boxes[i - 1].width - 0.5,
    );
  }
}

test("transport labels stay on one line at 1024 px", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 700 });
  await start(page);
  await run(
    page,
    'r = Rect(x=100, y=100, w=100, h=100)\nr.key(x=100, at=0, ease="linear")\nr.key(x=900, at=1, ease="linear")',
  );
  await expectOneLine(page);
  await page.getByLabel("Forward one frame").click();
  // The readouts are hidden here; a wide window shows that the playhead moved one frame.
  await page.setViewportSize({ width: 1920, height: 1080 });
  await expect(readout(page)).toHaveText(/^f 001 \//);
});

test("narrow panels hide the readouts first and keep the buttons", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 700 });
  await start(page);
  await expect(seconds(page)).toBeVisible();
  await expect(readout(page)).toBeVisible();
  const before = (await page.getByLabel("Back one frame").boundingBox())!;

  // The seconds go first, then the frame readout; the buttons never change.
  await page.setViewportSize({ width: 1150, height: 700 });
  await expect(seconds(page)).toBeHidden();
  await expect(readout(page)).toBeVisible();
  await expectOneLine(page);

  await page.setViewportSize({ width: 1000, height: 700 });
  await expect(readout(page)).toBeHidden();
  const after = (await page.getByLabel("Back one frame").boundingBox())!;
  expect([after.width, after.height]).toEqual([before.width, before.height]);
  await expectOneLine(page);
});
