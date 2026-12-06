import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { expectEcho, undo } from "./support/panel";
import { prompt, run, start, value } from "./support/timeline";

const marker = (page: Page, track: string, at: number) =>
  page.locator(`[data-track="${track}"] [data-key="${at}"]`);
const readout = (page: Page) => page.getByTestId("timeline-readout");

async function animated(page: Page) {
  await start(page);
  await run(
    page,
    [
      "r = Rect(x=100, y=100, w=100, h=100)",
      'r.key(x=0, at=0, ease="linear"); r.key(x=500, at=0.5, ease="linear"); r.key(x=1000, at=1, ease="linear")',
      "r.key(opacity=1, at=0); r.key(opacity=0.4, at=1)",
    ].join("\n"),
  );
  await expect(readout(page)).toContainText("/ 030");
}

/** Drags a marker horizontally by `dx` pixels. */
async function dragBy(page: Page, track: string, at: number, dx: number, shift = false) {
  const box = (await marker(page, track, at).boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  if (shift) await page.keyboard.down("Shift");
  await page.mouse.move(x + dx, y, { steps: 8 });
  return async () => {
    await page.mouse.up();
    if (shift) await page.keyboard.up("Shift");
  };
}

/** Pixels per second along the track area. */
async function pxPerSecond(page: Page) {
  const zero = (await marker(page, "rect1.x", 0).boundingBox())!;
  const one = (await marker(page, "rect1.x", 1000).boundingBox())!;
  return one.x - zero.x;
}

test("a click selects a key and moves the playhead; Shift-click adds and removes", async ({ page }) => {
  await animated(page);
  await marker(page, "rect1.x", 500).click();
  await expect(marker(page, "rect1.x", 500)).toHaveAttribute("data-selected", "true");
  await expect(readout(page)).toHaveText("f 015 / 030");
  await marker(page, "rect1.opacity", 1000).click({ modifiers: ["Shift"] });
  await expect(page.locator("[data-key][data-selected]")).toHaveCount(2);
  await marker(page, "rect1.x", 500).click({ modifiers: ["Shift"] });
  await expect(page.locator("[data-key][data-selected]")).toHaveCount(1);
});

test("dragging a key retimes it with one undo step and an echo", async ({ page }) => {
  await animated(page);
  await marker(page, "rect1.x", 1000).click();
  const second = await pxPerSecond(page);
  const release = await dragBy(page, "rect1.x", 1000, -second * 0.2);
  await expect(page.getByTestId("drag-offset")).toHaveText("−0.20 s");
  await expect(page.locator("[data-replaced-key]")).toHaveCount(0);
  await release();
  await expectEcho(page, 'rect1.shift_keys(-0.2, "x", at=1)');
  await expect(await value(page, "[k[1] for k in r.keys('x')]")).toHaveText("[0.0, 0.5, 0.8]");
  await undo(page);
  await expect(await value(page, "[k[1] for k in r.keys('x')]")).toHaveText("[0.0, 0.5, 1.0]");
});

test("two selected keys move together, and a key dropped on another replaces it", async ({ page }) => {
  await animated(page);
  await marker(page, "rect1.x", 1000).click();
  await marker(page, "rect1.opacity", 1000).click({ modifiers: ["Shift"] });
  const second = await pxPerSecond(page);
  const release = await dragBy(page, "rect1.x", 1000, -second * 0.5);
  await release();
  await expect(await value(page, "[k[1] for k in r.keys('opacity')]")).toHaveText("[0.0, 0.5]");
  // rect1.x's key at 1.0 landed on the one at 0.5 and replaced it.
  await expect(await value(page, "r.keys('x')")).toHaveText("[(1, 0.0, 0, 'linear'), (1, 0.5, 1000, 'linear')]");
});

test("dragging past the segment start stops at 0", async ({ page }) => {
  await animated(page);
  await marker(page, "rect1.opacity", 1000).click();
  const second = await pxPerSecond(page);
  const release = await dragBy(page, "rect1.opacity", 1000, -second * 1.2);
  await expect(page.getByTestId("drag-offset")).toHaveText("−1.00 s");
  // The key at 0 that the drop replaces is ringed while the drag runs, on its own track only.
  await expect(page.locator('[data-track="rect1.opacity"] [data-replaced-key="0"]')).toBeVisible();
  await expect(page.locator("[data-replaced-key]")).toHaveCount(1);
  await release();
  await expect(page.locator("[data-replaced-key]")).toHaveCount(0);
  await expect(await value(page, "r.keys('opacity')")).toHaveText("[(1, 0.0, 0.4, 'ease-in-out')]");
});

test("a rectangle selects keys and Delete removes them", async ({ page }) => {
  await animated(page);
  const a = (await marker(page, "rect1.x", 500).boundingBox())!;
  const b = (await marker(page, "rect1.opacity", 1000).boundingBox())!;
  await page.mouse.move(a.x - 6, a.y - 4);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width + 6, b.y + b.height + 4, { steps: 5 });
  await page.mouse.up();
  await expect(page.locator("[data-key][data-selected]")).toHaveCount(3);
  await page.keyboard.press("Delete");
  await expect(await value(page, "len(r.keys('x')) + len(r.keys('opacity'))")).toHaveText("2");
});

test("the tooltip shows property, time, value and easing", async ({ page }) => {
  await animated(page);
  await marker(page, "rect1.x", 500).hover();
  const tooltip = page.getByTestId("key-tooltip");
  await expect(tooltip).toContainText("x · 0.50 s · f 015");
  await expect(tooltip).toContainText("500 · linear");
});

test("the first key's tooltip says its easing has no effect", async ({ page }) => {
  await animated(page);
  await marker(page, "rect1.opacity", 0).hover();
  await expect(page.getByTestId("key-tooltip")).toContainText("first in segment");
});

test("the key menu sets the easing of every selected key", async ({ page }) => {
  await animated(page);
  await marker(page, "rect1.x", 1000).click();
  await marker(page, "rect1.x", 1000).click({ button: "right" });
  const menu = page.getByTestId("timeline-menu");
  await menu.getByText("Ease").click();
  await page.getByRole("menuitemcheckbox", { name: "ease-out" }).dispatchEvent("click");
  await expectEcho(page, 'rect1.ease_keys("ease-out", "x", at=1)');
  await expect(await value(page, "r.keys('x')[2][3]")).toHaveText("ease-out");
  // The current easing is checked in the menu.
  await marker(page, "rect1.x", 1000).click({ button: "right" });
  await page.getByTestId("timeline-menu").getByText("Ease").click();
  await expect(page.getByRole("menuitemcheckbox", { name: "ease-out" })).toHaveAttribute("aria-checked", "true");
});

test("double-clicking a track adds a key holding the value there", async ({ page }) => {
  await animated(page);
  const zero = (await marker(page, "rect1.x", 0).boundingBox())!;
  const half = (await marker(page, "rect1.x", 500).boundingBox())!;
  // 0.3 s, a whole frame, between the keys at 0 and 0.5.
  await page.mouse.dblclick(zero.x + (half.x - zero.x) * 0.6 + zero.width / 2, zero.y + zero.height / 2);
  await expectEcho(page, 'rect1.key("x", at=0.3)');
  await expect(await value(page, "r.keys('x')[1][1:3]")).toHaveText("(0.3, 300)");
});

test("the track menu clears the track in this segment", async ({ page }) => {
  await animated(page);
  const area = page.locator('[data-track-area="rect1:opacity"]');
  const box = (await area.boundingBox())!;
  await page.mouse.click(box.x + box.width * 0.3, box.y + box.height / 2, { button: "right" });
  await page.getByTestId("timeline-menu").getByText("Clear track in this segment").click();
  await expectEcho(page, 'rect1.clear_keys("opacity")');
  await expect(await value(page, "r.keys('opacity')")).toHaveText("[]");
});

test("a position key on a child of a row is refused with the reason", async ({ page }) => {
  await start(page);
  await run(page, "col = Column(Rect(w=50, h=50), Rect(w=50, h=50), x=0, y=0)");
  await prompt(page).click();
  await page.keyboard.insertText('scene.pick("rect1").key("x", at=0.5)');
  await page.keyboard.press("Shift+Enter");
  await expect(page.getByTestId("console-log").locator('[data-kind="error"]').last()).toContainText("row or column");
});

async function grouped(page: Page) {
  await start(page);
  await run(
    page,
    [
      "a = Rect(x=100, y=100, w=100, h=100); b = Rect(x=400, y=100, w=100, h=100)",
      'a.key(x=100, at=0); a.key(x=300, at=1); b.key(opacity=1, at=0.2); b.key(opacity=0.5, at=0.8)',
      "g = Group(a, b)",
    ].join("\n"),
  );
  await expect(page.locator('[data-track-header="rect1"]')).toBeVisible();
}

test("a group collapsed in the tree is one summary row, and expanding it in either place expands both", async ({ page }) => {
  await grouped(page);
  await page.locator('[data-tree-toggle="group1"]').click();
  await expect(page.locator('[data-track-header="group1"]')).toContainText("2 tracks");
  await expect(page.locator("[data-track]")).toHaveCount(0);
  await page.getByLabel("Expand group1").last().click();
  await expect(page.locator('[data-track-header="group1"]')).toHaveCount(0);
  await expect(page.locator('[data-tree-toggle="group1"]')).toHaveAttribute("aria-label", "Collapse group1");
});

test("dragging a band moves every key under it, with one statement per element", async ({ page }) => {
  await grouped(page);
  await page.locator('[data-tree-toggle="group1"]').click();
  const band = (await page.locator('[data-band="group1"]').boundingBox())!;
  const second = band.width - 8; // the band spans 0 to 1 s, plus 4 px each side
  await page.mouse.move(band.x + band.width / 2, band.y + band.height / 2);
  await page.mouse.down();
  await page.mouse.move(band.x + band.width / 2 + second * 0.5, band.y + band.height / 2, { steps: 8 });
  await page.mouse.up();
  await expectEcho(page, "scene.pick(\"rect1\", \"rect2\").shift_keys(0.5)");
  await expect(await value(page, "[k[1] for k in a.keys('x')] + [k[1] for k in b.keys('opacity')]")).toHaveText(
    "[0.5, 1.5, 0.7, 1.3]",
  );
});

test("a header's caret folds its tracks", async ({ page }) => {
  await grouped(page);
  await page.getByLabel("Collapse rect1").last().click();
  await expect(page.locator('[data-track="rect1.x"]')).toHaveCount(0);
  await expect(page.locator('[data-band="rect1"]')).toBeVisible();
});

test("Alt-dragging a stretch handle scales the selection", async ({ page }) => {
  await animated(page);
  await marker(page, "rect1.x", 0).click();
  await marker(page, "rect1.x", 1000).click({ modifiers: ["Shift"] });
  const handle = (await page.locator('[data-stretch="right"]').boundingBox())!;
  const second = await pxPerSecond(page);
  await page.keyboard.down("Alt");
  await page.mouse.move(handle.x + 2, handle.y + 7);
  await page.mouse.down();
  await page.mouse.move(handle.x + 2 + second * 0.5, handle.y + 7, { steps: 8 });
  await expect(page.getByTestId("drag-offset")).toHaveText("×1.50");
  await page.mouse.up();
  await page.keyboard.up("Alt");
  await expect(await value(page, "[k[1] for k in r.keys('x')]")).toHaveText("[0.0, 0.5, 1.5]");
});

test("Ctrl+wheel zooms so close keys can be dragged apart, and Fit shows the whole segment", async ({ page }) => {
  await start(page);
  await run(page, 'r = Rect(x=0, y=0, w=50, h=50)\nr.key(x=0, at=10); r.key(x=50, at=10.1); r.key(x=100, at=20)');
  await page.locator('[data-track="rect1.x"] [data-key="10000"]').waitFor();
  const near = (await marker(page, "rect1.x", 10000).boundingBox())!;
  const ruler = page.getByTestId("timeline-ruler");
  await page.mouse.move(near.x + near.width / 2, near.y + near.height / 2);
  await page.keyboard.down("Control");
  for (let i = 0; i < 14; i += 1) await page.mouse.wheel(0, -100);
  await page.keyboard.up("Control");
  await expect(page.getByLabel("Fit segment")).not.toHaveAttribute("data-fitted", "true");
  const a = (await marker(page, "rect1.x", 10000).boundingBox())!;
  const b = (await marker(page, "rect1.x", 10100).boundingBox())!;
  expect(b.x - a.x).toBeGreaterThan(20);
  await marker(page, "rect1.x", 10100).click();
  await expect(marker(page, "rect1.x", 10100)).toHaveAttribute("data-selected", "true");
  await expect(marker(page, "rect1.x", 10000)).not.toHaveAttribute("data-selected", "true");
  await page.getByLabel("Fit segment").click();
  await expect(page.getByLabel("Fit segment")).toHaveAttribute("data-fitted", "true");
  await expect(ruler).toContainText("20s");
});

test("an empty segment spans 2 s, and the selected element's track takes a key there", async ({ page }) => {
  await animated(page);
  await run(page, "playhead.time = 1\ncue()\nr.select()");
  await expect(page.getByTestId("single-frame")).toBeVisible();
  const area = page.locator('[data-track-area="rect1:x"]');
  const box = (await area.boundingBox())!;
  await page.mouse.dblclick(box.x + box.width * 0.25, box.y + box.height / 2);
  await expectEcho(page, 'rect1.key("x", at=0.5)');
});

test("each easing has its own marker shape, and the default is ease-in-out", async ({ page }) => {
  await start(page);
  await run(page, 'r = Rect(x=0, y=0, w=50, h=50)\nr.key(x=0, at=0); r.key(x=100, at=1)');
  const key = marker(page, "rect1.x", 1000);
  await expect(key).toHaveAttribute("data-ease", "ease-in-out");
  const shape = () => key.locator("path").getAttribute("d");
  const shapes = new Set([await shape()]);
  for (const ease of ["linear", "ease-in", "ease-out", "step"]) {
    await key.click({ button: "right" });
    await page.getByTestId("timeline-menu").getByText("Ease").click();
    await page.getByRole("menuitemcheckbox", { name: ease, exact: true }).dispatchEvent("click");
    await expect(key).toHaveAttribute("data-ease", ease);
    shapes.add(await shape());
  }
  expect(shapes.size).toBe(5);
});

test("the track menu holds the previous value at the clicked time", async ({ page }) => {
  await animated(page);
  const area = page.locator('[data-track-area="rect1:x"]');
  const zero = (await marker(page, "rect1.x", 500).boundingBox())!;
  const one = (await marker(page, "rect1.x", 1000).boundingBox())!;
  // 0.8 s, between the keys at 0.5 and 1 s.
  await page.mouse.click(zero.x + (one.x - zero.x) * 0.6 + zero.width / 2, zero.y + zero.height / 2, { button: "right" });
  await page.getByTestId("timeline-menu").getByText("Hold previous value here").click();
  await expectEcho(page, 'rect1.key("x", at=0.8, hold=True)');
  await expect(await value(page, "r.keys('x')[2][1:3]")).toHaveText("(0.8, 500)");
  expect(area).toBeTruthy();
});

test("the properties panel holds the previous value at the playhead", async ({ page }) => {
  await animated(page);
  await run(page, "playhead.time = 0.8\nr.select()");
  // The panel shows the playhead's moment first: between keys.
  await expect(page.getByTestId("property-grid").locator('[data-member="x"]')).toHaveAttribute(
    "data-source",
    "interpolated",
  );
  await page.getByTestId("label-x").click();
  await page.getByTestId("menu-hold-x").click();
  await expect(await value(page, "r.keys('x')[2][1:3]")).toHaveText("(0.8, 500)");
});

test("Wait at the end makes the segment longer, and Remove time takes it back", async ({ page }) => {
  await animated(page);
  await page.getByLabel("Segment end").click();
  await page.getByLabel("Wait").click();
  await expectEcho(page, "scene.insert_time(0.5, at=1)");
  await expect(page.getByTestId("timeline-readout")).toContainText("f 045 / 045");
  await page.getByLabel("Segment start").click();
  await run(page, "playhead.time = 1");
  await page.getByLabel("Remove time").click();
  await expectEcho(page, "scene.remove_time(0.5, at=1)");
  await expect(page.getByTestId("timeline-readout")).toContainText("/ 030");
});

test("time after the last key is marked idle, and its menu removes it", async ({ page }) => {
  await animated(page);
  await expect(page.getByTestId("idle-tail")).toHaveCount(0);
  await page.getByLabel("Segment end").click();
  await page.getByLabel("Wait").click();
  await expectEcho(page, "scene.insert_time(0.5, at=1)");
  // Hatched from the last key, at 1 s, to the new end.
  await expect(page.getByTestId("idle-tail")).toHaveAttribute("data-from", "1000");
  await expect(page.getByTestId("idle-tag")).toHaveAttribute("title", /Nothing changes for the last 0\.5 s/);
  await page.getByTestId("idle-tag").click({ button: "right" });
  await page.getByRole("menuitem", { name: "Remove idle time" }).click();
  await expectEcho(page, "scene.remove_time(0.5, at=1, segment=1)");
  await expect(page.getByTestId("idle-tail")).toHaveCount(0);
  await expect(readout(page)).toContainText("/ 030");

  // The segment's thumbnail has the same command.
  await page.getByLabel("Wait").click();
  await expect(page.getByTestId("idle-tail")).toBeVisible();
  await page.getByLabel("Segment 1", { exact: true }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Remove idle time" }).click();
  await expect(page.getByTestId("idle-tail")).toHaveCount(0);
});

test("Wait in the middle pauses the motion and moves later keys", async ({ page }) => {
  await animated(page);
  await run(page, "playhead.time = 0.3");
  await page.getByTestId("time-amount").fill("1");
  await page.getByLabel("Wait").click();
  await expectEcho(page, "scene.insert_time(1, at=0.3)");
  // The playhead moves to where the inserted time ends: 1.3 s.
  await expect(page.getByTestId("timeline-readout")).toContainText("f 039 / 060");
  await expect(await value(page, "[k[1] for k in r.keys('x')]")).toHaveText("[0.0, 0.3, 1.5, 2.0]");
});

test("the timeline marks a single frame, and where a short segment ends", async ({ page }) => {
  await start(page);
  // No time yet: the end is at frame 0, and a note replaces the time labels.
  await expect(page.getByTestId("single-frame")).toBeVisible();
  await expect(page.getByTestId("segment-end")).toHaveAttribute("data-ms", "0");
  await expect(page.getByTestId("after-end")).toBeVisible();
  await expect(page.getByTestId("time-range")).toHaveCount(0);
  await expect(page.getByTestId("timeline-ruler")).toHaveText("Single frame · Wait adds time");
  await page.getByLabel("Wait").click();
  await expectEcho(page, "scene.insert_time(0.5, at=0)");
  const end = page.getByTestId("segment-end");
  await expect(end).toHaveAttribute("data-ms", "500");
  await expect(page.getByTestId("single-frame")).toHaveCount(0);
  await expect(page.getByTestId("timeline-ruler")).toContainText("f15");
  const ruler = (await page.getByTestId("timeline-ruler").boundingBox())!;
  const line = (await end.boundingBox())!;
  // Half of the 1 s ruler.
  expect(Math.abs(line.x - (ruler.x + ruler.width / 2))).toBeLessThan(3);
  const after = (await page.getByTestId("after-end").boundingBox())!;
  expect(Math.abs(after.x - line.x)).toBeLessThan(1);
  expect(after.x + after.width).toBeGreaterThan(ruler.x + ruler.width);
  // The playhead's range is tinted up to the end.
  const range = (await page.getByTestId("time-range").boundingBox())!;
  expect(Math.abs(range.x - ruler.x)).toBeLessThan(1);
  expect(Math.abs(range.x + range.width - line.x)).toBeLessThan(1);
});

test("typing a duration retimes the segment, in one undo step", async ({ page }) => {
  await animated(page);
  const field = page.getByTestId("segment-duration");
  await expect(field).toHaveValue("1");
  await field.fill("2");
  await field.press("Enter");
  await expectEcho(page, "scene.segments[0].duration = 2");
  await expect(readout(page)).toContainText("/ 060");
  await expect(await value(page, "[k[1] for k in r.keys('x')]")).toHaveText("[0.0, 1.0, 2.0]");
  await undo(page);
  await expect(readout(page)).toContainText("/ 030");
});

test("a duration of 0 on a keyed segment is refused and the field shows the old value", async ({ page }) => {
  await animated(page);
  const field = page.getByTestId("segment-duration");
  await field.fill("0");
  await field.press("Enter");
  await expect(field).toHaveValue("1");
  await expect(readout(page)).toContainText("/ 030");
});
