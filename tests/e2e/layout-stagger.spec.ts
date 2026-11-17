import { expect } from "@playwright/test";
import { test } from "./support/test";
import { launch, open } from "./support/editor";
import { run, selectInTree, showing, value } from "./support/panel";
import { lastEcho, undoCount } from "./support/tools";

test.use({ viewport: { width: 1600, height: 1000 } });

const BULLETS = "for i in range(4): Text(f'Point {i + 1}', x=200, y=150 + i * 100)";
const ids = ["text1", "text2", "text3", "text4"];

/** Selects the four bullets through the console, which a fourth Ctrl+click in the tree can miss. */
async function selectAll(page: import("@playwright/test").Page) {
  await run(page, `scene.pick(${ids.map((id) => `"${id}"`).join(", ")}).select()`);
  await expect(page.getByTestId("panel-header")).toContainText("4 elements");
}

test("badges preview each birth; too few segments disable Apply until cues are added (US7)", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, BULLETS);
  await run(page, "cue(); cue()");
  await selectAll(page);
  await page.getByTestId("strip-stagger").click();
  const popover = page.getByTestId("stagger-popover");
  await expect(popover).toBeVisible();
  await page.getByLabel("From segment").selectOption("2");
  await expect(page.getByTestId("popover-error")).toContainText("more segments are needed");
  await expect(page.getByRole("button", { name: "Apply" })).toBeDisabled();
  await page.getByLabel("Add cues if missing").check();
  await expect(page.locator("[data-birth-badge]")).toHaveText(["seg 2", "seg 3", "seg 4", "seg 5"]);
  const before = await undoCount(page);
  await selectAll(page);
  await page.getByTestId("strip-stagger").click();
  await page.getByLabel("From segment").selectOption("2");
  await page.getByLabel("Add cues if missing").check();
  await page.getByRole("button", { name: "Apply" }).click();
  await expect.poll(() => lastEcho(page)).toBe(
    'scene.pick("text1", "text2", "text3", "text4").stagger_births(start=2, order="top", fade=0.3, cues=True)',
  );
  await expect(await value(page, "[t.born for t in scene.pick('text1', 'text2', 'text3', 'text4')]")).toHaveText(
    "[2, 3, 4, 5]",
  );
  expect(await undoCount(page)).toBe(before + 1);
  await editor.stop();
});

test("Cancel changes nothing; one element is refused; children list and palette open it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, BULLETS);
  await run(page, "cue(); cue(); cue()");
  await selectAll(page);
  await page.getByTestId("strip-stagger").click();
  await page.getByLabel("From segment").selectOption("1");
  await expect(page.locator("[data-birth-badge]")).toHaveCount(4);
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.locator("[data-birth-badge]")).toHaveCount(0);
  await expect(await value(page, "text4.born")).toHaveText("None");

  await selectInTree(page, "text1");
  await page.keyboard.press("Control+k");
  await page.getByTestId("command-palette").getByLabel("Command").fill("stagger");
  await expect(page.locator('[data-action="stagger"]')).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");

  await run(page, "Column(*scene.pick('text1', 'text2', 'text3', 'text4'))");
  await selectInTree(page, "column1");
  // Feature 012: the button is in the Layout tab; the children list is gone (FR-017).
  await (await showing(page, page.getByTestId("children-stagger"))).click();
  await expect(page.getByTestId("stagger-popover")).toBeVisible();
  await expect(page.locator("[data-birth-badge]")).toHaveCount(0);
  await editor.stop();
});
