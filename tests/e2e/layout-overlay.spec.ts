import { expect } from "@playwright/test";
import { test } from "./support/test";
import { launch, open } from "./support/editor";
import { run, selectInTree, value } from "./support/panel";
import { lastEcho, undoCount } from "./support/tools";

test.use({ viewport: { width: 1600, height: 1000 } });

const SETUP = [
  'Column(*[Text(f"Point {i}") for i in range(1, 5)], gap=24, name="bullets", x=200, y=150)',
  "cue(); cue()",
  "bullets.children[2].born = 2; bullets.children[3].born = 3",
  "playhead.go(1)",
];

test("a column shows its outline, label, gap bars and reserved slots (US4)", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  for (const command of SETUP) await run(page, command);
  await selectInTree(page, "column1");
  await expect(page.getByTestId("layout-label")).toHaveText("bullets ↓ · gap 24");
  await expect(page.locator("[data-gap]")).toHaveCount(3);
  await expect(page.locator("[data-reserved-label]")).toHaveText([
    "reserved · born seg 2",
    "reserved · born seg 3",
  ]);
  await editor.stop();
});

test("dragging a gap bar changes every gap live, as one undo step", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  for (const command of SETUP) await run(page, command);
  await selectInTree(page, "column1");
  const steps = await undoCount(page);
  // Counting undoes and redoes, which clears the selection.
  await selectInTree(page, "column1");
  const bar = page.locator('[data-gap="0"]');
  const box = (await bar.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2 + 10, { steps: 3 });
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2 + 20, { steps: 3 });
  await page.mouse.up();
  await expect.poll(() => lastEcho(page)).toMatch(/^column1\.gap = \d+$/);
  const gap = Number((await lastEcho(page))!.split("= ")[1]);
  expect(gap).toBeGreaterThan(24);
  expect(await undoCount(page)).toBe(steps + 1);
  await editor.stop();
});

test("+ item adds text through the editor, born at the next segment with a new cue", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  for (const command of SETUP) await run(page, command);
  await selectInTree(page, "column1");
  await page.getByTestId("add-item").click();
  const text = page.getByTestId("markup-text").locator(".cm-content");
  await expect(text).toBeFocused();
  await page.keyboard.type("Point 5");
  await page.keyboard.press("Escape");
  await expect.poll(() => lastEcho(page)).toBe('column1.add_item("Point 5")');
  await expect(await value(page, "len(bullets.children)")).toHaveText("5");
  await expect(await value(page, "bullets.children[4].born")).toHaveText("4");
  await expect(await value(page, "len(scene.segments)")).toHaveText("4");
  await editor.stop();
});

test("+ item on shapes runs add_item(); reserve off hides the slots", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Column(Rect(w=80, h=40), Rect(w=80, h=40), gap=10, x=200, y=200)");
  await selectInTree(page, "column1");
  await page.getByTestId("add-item").click();
  await expect.poll(() => lastEcho(page)).toBe("column1.add_item()");
  await expect(await value(page, "len(column1.children)")).toHaveText("3");

  for (const command of SETUP) await run(page, command.replace("column1", "column2"));
  await run(page, "bullets.reserve = False");
  await selectInTree(page, "column2");
  await expect(page.locator("[data-reserved-label]")).toHaveCount(0);
  await editor.stop();
});
