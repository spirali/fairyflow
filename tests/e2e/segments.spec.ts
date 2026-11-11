import { expect, test } from "@playwright/test";
import { focusCanvas, log, prompt, run, start, thumb } from "./support/timeline";

test("the strip shows each segment and moves between them", async ({ page }) => {
  await start(page);
  await expect(thumb(page, 0)).toBeVisible();
  await run(page, 'cue("one")\ncue("two")');
  await expect(thumb(page, 2)).toBeVisible();
  await expect(thumb(page, 0).locator("[data-segment-label]")).toHaveText("1 one");
  await expect(thumb(page, 2)).toHaveAttribute("data-current", "true");

  await thumb(page, 0).click();
  await expect(thumb(page, 0)).toHaveAttribute("data-current", "true");
  await expect(page.getByTestId("timeline-segment")).toHaveText("· seg 1");

  await focusCanvas(page);
  await page.keyboard.press("PageDown");
  await expect(thumb(page, 1)).toHaveAttribute("data-current", "true");
  await page.keyboard.press("PageUp");
  await expect(thumb(page, 0)).toHaveAttribute("data-current", "true");

  await page.getByLabel("Last segment").click();
  await expect(thumb(page, 2)).toHaveAttribute("data-current", "true");
  await page.getByLabel("First segment").click();
  await expect(thumb(page, 0)).toHaveAttribute("data-current", "true");
});

test("the jump box takes a number and a cue name", async ({ page }) => {
  await start(page);
  await run(page, 'cue("one")\ncue("two")');
  await page.getByTestId("segment-counter").click();
  await page.getByLabel("Go to segment").fill("1");
  await page.keyboard.press("Enter");
  await expect(thumb(page, 0)).toHaveAttribute("data-current", "true");
  await page.getByTestId("segment-counter").click();
  await page.getByLabel("Go to segment").fill("two");
  await page.keyboard.press("Enter");
  await expect(thumb(page, 1)).toHaveAttribute("data-current", "true");
  await expect(page.getByTestId("segment-counter")).toContainText("2 / 3");
});

test("cues are added, renamed and deleted, echoing each", async ({ page }) => {
  await start(page);
  await page.getByLabel("Add cue at playhead").click();
  await expect(thumb(page, 1)).toBeVisible();
  await expect(log(page).locator('[data-kind="echo"]').last()).toHaveText("# cue()");

  await thumb(page, 0).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Rename cue" }).click();
  await page.getByLabel("Name", { exact: true }).fill("reveal");
  await page.keyboard.press("Enter");
  await expect(thumb(page, 0).locator("[data-segment-label]")).toHaveText("1 reveal");
  await expect(log(page).locator('[data-kind="echo"]').last()).toHaveText(
    '# scene.segments[0].cue = "reveal"',
  );

  await thumb(page, 0).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Delete cue" }).click();
  await expect(thumb(page, 1)).toHaveCount(0);
  await expect(log(page).locator('[data-kind="echo"]').last()).toHaveText(
    "# scene.segments[0].delete_cue()",
  );
});

test("the last segment has no cue menu", async ({ page }) => {
  await start(page);
  await thumb(page, 0).click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "Delete cue" })).toHaveCount(0);
});

test("a thumbnail updates within a second of a change", async ({ page }) => {
  await start(page);
  await run(page, "cue()");
  const image = thumb(page, 0).locator("img");
  await expect(image).toBeVisible({ timeout: 2000 });
  const before = await image.getAttribute("src");
  await run(page, 'Rect(x=200, y=200, w=1200, h=600, fill="red")');
  await expect
    .poll(() => image.getAttribute("src"), { timeout: 1000, intervals: [50] })
    .not.toBe(before);
});

test("a cue name already in use is refused next to its thumbnail", async ({ page }) => {
  await start(page);
  await run(page, 'cue("one")\ncue("two")');
  await thumb(page, 1).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Rename cue" }).click();
  await page.getByLabel("Name", { exact: true }).fill("one");
  await page.keyboard.press("Enter");
  const error = page.getByTestId("rename-error");
  await expect(error).toContainText("already used");
  await expect(page.getByRole("status")).toHaveCount(0);
  await expect(page.getByLabel("Name", { exact: true })).toHaveValue("one");
  await page.getByLabel("Name", { exact: true }).fill("three");
  await expect(error).toHaveCount(0);
  await page.keyboard.press("Enter");
  await expect(thumb(page, 1).locator("[data-segment-label]")).toHaveText("2 three");
});

test("a rename failing in a command is reported in the console, not at the item", async ({
  page,
}) => {
  await start(page);
  await run(page, 'cue("one")\ncue("two")\nRect()\nRect()');
  await prompt(page).click();
  await page.keyboard.insertText('rect2.name = "rect1"');
  await page.keyboard.press("Shift+Enter");
  await expect(log(page).locator('[data-kind="error"]').last()).toContainText("already used");
  await expect(page.getByTestId("rename-error")).toHaveCount(0);
  await expect(page.getByRole("status")).toHaveCount(0);
  await page.keyboard.press("Control+A");
  await page.keyboard.insertText('scene.segments[1].cue = "one"');
  await page.keyboard.press("Shift+Enter");
  await expect(log(page).locator('[data-kind="error"]').last()).toContainText("already used");
  await expect(page.getByTestId("rename-error")).toHaveCount(0);
});
