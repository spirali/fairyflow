import { type Locator, type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { click, elementRow, overlay } from "./support/editor";
import { focusCanvas, log, run, start, thumb, value } from "./support/timeline";

async function fourSegments(page: Page) {
  await start(page);
  await run(page, 'cue()\ncue()\ncue()\nr = Rect(x=100, y=100, w=200, h=200)\nplayhead.go(1)');
  await expect(elementRow(page, "rect1")).toBeVisible();
}

test("a dead element is marked in the tree and can be selected there", async ({ page }) => {
  await fourSegments(page);
  await run(page, "r.born = 2");
  const row = elementRow(page, "rect1");
  await expect(row).toHaveAttribute("data-alive", "false");
  await expect(row).toHaveClass(/text-neutral-500/);
  // Lifetimes are shown and edited in the segment strip, not in the tree (feature 026).
  await expect(page.getByTestId("lifetime-ruler")).toHaveCount(0);
  await expect(page.locator("[data-lifetime]")).toHaveCount(0);
  await row.click();
  await expect(row).toHaveAttribute("data-selected", "true");
  await expect(overlay(page, "rect1")).toHaveCount(0);
  await thumb(page, 1).click();
  await expect(row).toHaveAttribute("data-alive", "true");
});

const bar = (page: Page) => page.getByTestId("strip-lifetime");
const handle = (page: Page, edge: "born" | "dies") =>
  page.locator(`[data-strip-lifetime-handle="${edge}"]`);
const echo = (page: Page) => log(page).locator('[data-kind="echo"]').last();

async function center(target: Locator) {
  const box = (await target.boundingBox())!;
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

/** Presses on a handle of the strip's bar, leaving the button down. */
async function grab(page: Page, edge: "born" | "dies") {
  const at = await center(handle(page, edge));
  await page.mouse.move(at.x, at.y);
  await page.mouse.down();
}

test("dragging the strip bar's end changes the lifetime, as one undo step with an echo", async ({
  page,
}) => {
  await start(page);
  await run(page, "cue()\n".repeat(7) + "r = Rect(x=100, y=100, w=200, h=200)\nplayhead.go(1)");
  await run(page, "r.born = 2\nr.dies = 4\nr.fade_in = 0.3");
  await elementRow(page, "rect1").click();
  await expect(bar(page)).toHaveAttribute("data-born-fade", "true");
  await expect(bar(page)).toHaveAttribute("data-dies-fade", "false");
  await expect(bar(page)).toHaveAttribute(
    "title",
    "born seg 2 · dies end of seg 4 · fade in 0.3s · out none",
  );
  // The bar runs under the thumbnails of segments 2 to 4.
  const [band, first, last] = await Promise.all(
    [bar(page), thumb(page, 1), thumb(page, 3)].map(async (l) => (await l.boundingBox())!),
  );
  expect(band.x).toBeCloseTo(first.x, 0);
  expect(band.x + band.width).toBeCloseTo(last.x + last.width, 0);

  await grab(page, "dies");
  const target = await center(thumb(page, 5));
  await page.mouse.move(target.x, target.y, { steps: 4 });
  // A preview only, until the release.
  await expect
    .poll(async () => (await bar(page).boundingBox())!.width)
    .toBeGreaterThan(band.width + 100);
  await page.mouse.up();
  await expect(echo(page)).toHaveText("# rect1.dies = 6");
  await expect(await value(page, "r.dies")).toHaveText("6");
  await run(page, "undo()");
  await expect(await value(page, "r.dies")).toHaveText("4");

  // Several selected elements show no bar.
  await run(page, "Rect(x=500, y=100)");
  await elementRow(page, "rect1").click();
  await expect(bar(page)).toBeVisible();
  await elementRow(page, "rect2").click({ modifiers: ["Control"] });
  await expect(bar(page)).toHaveCount(0);

  // Inside a component the bar has no handles.
  await run(
    page,
    "@ff2.component\ndef box(c):\n    c.add(Rect(w=c.w, h=40))\n",
  );
  await run(page, "Component(box, x=800, y=200, w=300, h=100)");
  await page.locator("[data-element-row][data-locked]").first().click();
  await expect(bar(page)).toHaveAttribute("title", /edit the component's parameters/);
  await expect(page.locator("[data-strip-lifetime-handle]")).toHaveCount(0);
});

test("holding a strip bar end at the edge scrolls the thumbnails", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 900 });
  await start(page);
  await run(page, "cue()\n".repeat(24) + "r = Rect(x=100, y=100)\nr.dies = 2\nplayhead.go(1)");
  await elementRow(page, "rect1").click();
  await expect(bar(page)).toBeVisible();
  const shown = () =>
    page
      .locator("[data-segment]")
      .evaluateAll((all) => all.map((t) => Number(t.getAttribute("data-segment"))));
  const before = Math.max(...(await shown()));
  expect(before).toBeLessThan(20);

  await grab(page, "dies");
  const past = await center(page.getByRole("button", { name: "Last segment" }));
  await page.mouse.move(past.x, past.y, { steps: 4 });
  await expect(thumb(page, before + 2)).toBeVisible();
  // Leaving the edge stops the scrolling.
  const middle = await center(thumb(page, before));
  await page.mouse.move(middle.x, middle.y);
  const last = Math.max(...(await shown()));
  const target = await center(thumb(page, last));
  await page.mouse.move(target.x, target.y);
  await page.mouse.up();
  await expect(await value(page, "r.dies")).toHaveText(String(last + 1));
  // The window follows the current segment again.
  await expect(thumb(page, 0)).toBeVisible();
});

test("B makes the selection born here with a fade, and Shift+B without", async ({ page }) => {
  await fourSegments(page);
  await run(page, "playhead.go(2)");
  await elementRow(page, "rect1").click();
  await focusCanvas(page);
  await elementRow(page, "rect1").click();
  await page.keyboard.press("b");
  await expect(log(page).locator('[data-kind="echo"]').last()).toHaveText("# rect1.born_here()");
  await expect(await value(page, "len(r.keys('opacity'))")).toHaveText("2");
  await run(page, "undo()");
  await elementRow(page, "rect1").click();
  await page.keyboard.press("Shift+B");
  await expect(log(page).locator('[data-kind="echo"]').last()).toHaveText(
    "# rect1.born_here(fade=None)",
  );
  await expect(await value(page, "r.born")).toHaveText("2");
  await expect(await value(page, "len(r.keys('opacity'))")).toHaveText("0");
});
