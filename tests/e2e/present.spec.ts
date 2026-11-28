import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { echoCount } from "./support/panel";
import { run, start, value } from "./support/timeline";

/** Two scenes: `timing` with three segments, then `after` with one. */
async function talk(page: Page) {
  const editor = await start(page);
  await run(
    page,
    [
      'scene.name = "timing"',
      "r = Rect(x=100, y=100, w=200, h=200)",
      'r.key(x=100, at=0, ease="linear"); r.key(x=900, at=0.5, ease="linear")',
      "playhead.time = 0.5",
      "cue()",
      'r.key(x=100, at=0.5, ease="linear")',
      "playhead.time = 0.5",
      "cue()",
      'project.add_scene("after")',
    ].join("\n"),
  );
  await expect(page.getByTestId("timeline-readout")).toBeVisible();
  return editor;
}

async function openPresent(page: Page, click: () => Promise<void>) {
  const popup = page.waitForEvent("popup");
  await click();
  const present = await popup;
  await expect(present.getByTestId("present-canvas")).toBeVisible();
  return present;
}

const title = (present: Page) => expect.poll(() => present.title());
/** The window's title at a place in the talk, whose project folder is `talk`. */
const at = (place: string) => `talk · ${place} — FairyFlow Present`;

test("Present opens a window at the playhead's segment, and the menu changes the start", async ({ page }) => {
  await talk(page);
  // The playhead is in segment 2 of timing.
  await run(page, 'scene_ref = project.scenes["timing"]; scene_ref.open(); playhead.segment = 2');
  const present = await openPresent(page, () => page.getByTestId("present-button").getByRole("button").first().click());
  await title(present).toBe(at("timing · seg 2/3"));

  await page.getByLabel("Present options").click();
  await page.getByRole("menuitemradio", { name: "Start from current scene" }).click();
  await title(present).toBe(at("timing · seg 1/3"));
  await expect(page.getByTestId("present-button").getByRole("button").first()).toHaveText("Present scene");

  await page.getByLabel("Present options").click();
  await page.getByRole("menuitemradio", { name: "Start from the beginning" }).click();
  await expect(page.getByTestId("present-button").getByRole("button").first()).toHaveText("Present all");
  // The main button repeats the last start, in the same window.
  await page.getByTestId("present-button").getByRole("button").first().click();
  await title(present).toBe(at("timing · seg 1/3"));
  expect(page.context().pages()).toHaveLength(2);
});

test("keys play through the talk and across scenes", async ({ page }) => {
  await talk(page);
  await run(page, 'project.scenes["timing"].open()');
  await page.getByLabel("Present options").click();
  const present = await openPresent(page, () =>
    page.getByRole("menuitemradio", { name: "Start from current scene" }).click(),
  );
  await title(present).toBe(at("timing · seg 1/3"));
  await present.keyboard.press("ArrowRight");
  await present.waitForTimeout(700);
  await present.keyboard.press("PageDown");
  await title(present).toBe(at("timing · seg 2/3"));
  await present.waitForTimeout(700);
  await present.keyboard.press("Space");
  await title(present).toBe(at("timing · seg 3/3"));
  // The last segment is empty: the next press opens the next scene.
  await present.keyboard.press("Enter");
  await title(present).toBe(at("after · seg 1/1"));
  await present.keyboard.press("ArrowLeft");
  await title(present).toBe(at("timing · seg 3/3"));
  await present.keyboard.press("Home");
  await title(present).toBe(at("timing · seg 1/3"));
  await present.keyboard.press("End");
  await title(present).toBe(at("timing · seg 3/3"));
});

test("F5 toggles full screen instead of reloading, and Escape closes the window", async ({ page }) => {
  await talk(page);
  const present = await openPresent(page, () => page.getByTestId("present-button").getByRole("button").first().click());
  // Headless browsers cannot really go full screen, so the request is counted instead.
  await present.evaluate(() => {
    const w = window as unknown as { marker: number; requests: number };
    w.marker = 42;
    w.requests = 0;
    document.documentElement.requestFullscreen = () => {
      w.requests += 1;
      return Promise.resolve();
    };
  });
  for (const key of ["F5", "f", "F11"]) await present.keyboard.press(key);
  const state = await present.evaluate(() => {
    const w = window as unknown as { marker?: number; requests: number };
    return [w.marker, w.requests];
  });
  // Still the same page (a reload would have dropped the marker), and three requests.
  expect(state).toEqual([42, 3]);
  const closed = present.waitForEvent("close");
  // The window closes while the key is still being delivered.
  await present.keyboard.press("Escape").catch(() => {});
  await closed;
});

test("an edit in the editor shows in the window, and nothing is echoed or moved", async ({ page }) => {
  await talk(page);
  await run(page, 'project.scenes["timing"].open()');
  const echoesBefore = await echoCount(page);
  const playheadBefore = await (await value(page, "playhead.time")).textContent();
  const present = await openPresent(page, () => page.getByTestId("present-button").getByRole("button").first().click());
  const pixel = () =>
    present.getByTestId("present-canvas").evaluate((canvas: HTMLCanvasElement) => {
      // The middle of rect1 at the start of the scene, in device pixels.
      const scale = canvas.width / 1920;
      const data = canvas.getContext("2d")!.getImageData(Math.round(200 * scale), Math.round(200 * scale), 1, 1).data;
      return Array.from(data.slice(0, 3)).join(",");
    });
  await expect.poll(pixel).not.toBe("0,0,0");
  const before = await pixel();
  await run(page, 'r.fill = "#ff0000"');
  await expect.poll(pixel, { timeout: 1000 }).toBe("255,0,0");
  expect(before).not.toBe("255,0,0");
  await present.keyboard.press("ArrowRight");
  // Only the console command above was echoed (as a command, not an echo line).
  expect(await echoCount(page)).toBe(echoesBefore);
  await expect(await value(page, "playhead.time")).toHaveText(playheadBefore ?? "");
});

test("stopping the editor closes the present window", async ({ page }) => {
  const editor = await talk(page);
  const present = await openPresent(page, () => page.getByTestId("present-button").getByRole("button").first().click());
  const closed = present.waitForEvent("close");
  await editor.stop();
  await closed;
});

test("Present reloads a window left without a connection, instead of leaving it blank", async ({ page }) => {
  await talk(page);
  const button = page.getByTestId("present-button").getByRole("button").first();
  const present = await openPresent(page, () => button.click());
  // The window loses its key (as after a reload without session storage): the page is blank.
  await present.evaluate(() => sessionStorage.clear());
  await present.reload();
  await expect(present.getByTestId("present-canvas")).toHaveCount(0);
  await expect(present.getByTestId("present-no-key")).toBeVisible();
  // Presenting again must load the present page afresh in the same window, with its key.
  await button.click();
  await expect(present.getByTestId("present-canvas")).toBeVisible();
  await title(present).toMatch(/^talk · timing · seg \d\/3 — FairyFlow Present$/);
});
