import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { drag } from "./support/editor";
import { focusCanvas, run, start, value } from "./support/timeline";

const rec = (page: Page) => page.getByTestId("record");

test("Rec shows and a drag at a cue animates into it and stays", async ({ page }) => {
  await start(page);
  await run(page, "r = Rect(x=100, y=100, w=100, h=100)\ncue()\nplayhead.go(1)");
  await rec(page).click();
  await expect(rec(page)).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByTestId("playhead")).toHaveAttribute("data-recording", "true");

  await drag(page, [150, 150], [400, 150]);
  await expect(await value(page, "r.keys('x')[1][2]")).toHaveText("350");
  // It stays where it was dropped, in the segment being edited.
  await expect(await value(page, "r.x")).toHaveText("350");
  await expect(await value(page, "playhead.segment")).toHaveText("1");

  await focusCanvas(page);
  await page.keyboard.press("Home");
  await expect(page.getByTestId("timeline-readout")).toHaveText("f 000 / 015");
  await page.keyboard.press("Space");
  await expect(page.getByTestId("timeline-readout")).toHaveText("f 015 / 015", { timeout: 3000 });
  await expect(await value(page, "r.x")).toHaveText("350");
});

test("a drag between keys with record off shifts the whole track", async ({ page }) => {
  await start(page);
  await run(
    page,
    'r = Rect(x=0, y=100, w=100, h=100)\nr.key(x=0, at=0, ease="linear")\nr.key(x=1000, at=1, ease="linear")\nplayhead.time = 0.5',
  );
  const { screen } = await import("./support/editor");
  const from = await screen(page, 550, 150);
  const to = await screen(page, 650, 150);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 4 });
  await page.mouse.up();
  await expect(await value(page, "[k[2] for k in r.keys('x')]")).toHaveText("[100, 1100]");
  await expect(page.getByTestId("edit-hint")).toHaveCount(0);
});
