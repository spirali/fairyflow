import { expect } from "@playwright/test";
import { test } from "./support/test";
import { launch, open } from "./support/editor";
import { run, selectInTree, value } from "./support/panel";
import { lastEcho, undoCount } from "./support/tools";

test.use({ viewport: { width: 1600, height: 1000 } });

const EIGHT = "for i in range(8): Rect(x=100 + i * 30, y=100 + i * 20, w=80, h=60)";
const ids = Array.from({ length: 8 }, (_, i) => `rect${i + 1}`);

test("Arrange in grid previews live without changing the document, then applies once (US6)", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, EIGHT);
  await selectInTree(page, ...ids);
  const before = await undoCount(page);
  await selectInTree(page, ...ids);
  await page.getByTestId("strip-grid").click();
  await expect(page.getByTestId("grid-popover")).toBeVisible();
  await page.getByLabel("Columns").fill("4");
  await page.getByLabel("Rows").fill("2");
  await page.getByLabel("Gap x").fill("30");
  await page.getByLabel("Gap y").fill("30");
  await expect(page.locator("[data-grid-cell]")).toHaveCount(8);
  // The preview changes nothing: the undo history is as it was.
  await expect(page.getByTestId("editor")).toHaveAttribute("data-can-undo", before > 0 ? "true" : "false");
  await page.getByRole("button", { name: "Apply" }).click();
  await expect.poll(() => lastEcho(page)).toMatch(/^grid\(scene\.pick\("rect1", .*\), 4, 2, gap=30, at=\(\d+, \d+\)\)$/);
  await expect(await value(page, "round(rect2.left.x - rect1.left.x)")).toHaveText("110");
  expect(await undoCount(page)).toBe(before + 1);
  await editor.stop();
});

test("the origin cross moves the grid; wrap in group makes grid1; Cancel changes nothing", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, EIGHT);
  await selectInTree(page, ...ids);
  await page.getByTestId("strip-grid").click();
  const origin = page.getByTestId("grid-origin");
  await expect(origin).toBeVisible();
  const box = (await origin.boundingBox())!;
  const x0 = Number(await page.getByLabel("Origin x").inputValue());
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 50, box.y + box.height / 2, { steps: 5 });
  await page.mouse.up();
  await expect.poll(async () => Number(await page.getByLabel("Origin x").inputValue())).toBeGreaterThan(x0 + 40);

  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByTestId("grid-popover")).toHaveCount(0);
  await expect(page.locator("[data-grid-cell]")).toHaveCount(0);

  await selectInTree(page, ...ids);
  await page.getByTestId("strip-grid").click();
  await page.getByLabel("Wrap in group").check();
  await page.getByRole("button", { name: "Apply" }).click();
  await expect.poll(() => lastEcho(page)).toMatch(/group=True\)$/);
  await expect(await value(page, "rect1.parent.name")).toHaveText("grid1");
  await editor.stop();
});

test("copies of one element from the Ctrl+G menu; row children refused; palette opens it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=80, h=60)");
  await selectInTree(page, "rect1");
  await page.getByTestId("slide").focus();
  await page.keyboard.press("Control+g");
  await page.getByTestId("group-menu").locator('[data-action="grid"]').click();
  await expect(page.locator('[data-source="copies"]')).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Apply" }).click();
  await expect.poll(() => lastEcho(page)).toMatch(/^grid\(rect1, 3, 2, gap=20, at=/);
  await expect(await value(page, "len(scene.elements)")).toHaveText("6");

  await run(page, "Column(Rect(w=50, h=50), Rect(w=50, h=50), x=900, y=100)");
  await selectInTree(page, "rect7", "rect8");
  await expect(page.getByTestId("strip-grid")).toHaveAttribute(
    "data-reason",
    "Children of a row or column are placed by it.",
  );

  await selectInTree(page, "rect1", "rect2");
  await page.keyboard.press("Control+k");
  await page.getByTestId("command-palette").getByLabel("Command").fill("grid");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("grid-popover")).toBeVisible();
  await editor.stop();
});
