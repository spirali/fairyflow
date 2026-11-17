import { field, showing } from "./support/panel";
import { rmSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./support/test";
import { elementRow, expectPixel, launch, open } from "./support/editor";
import { BLUE, RED, projectWithPng, run, saveLikeAnEditor, solidPng } from "./support/files";

test("a saved image reloads by itself and is not an undo step", async ({ page }) => {
  const root = projectWithPng();
  const editor = await launch(root);
  await open(page, editor);
  await run(page, 'Image("assets/a.png", x=100, y=100, w=400, h=400)');
  await expectPixel(page, 300, 300, RED);

  saveLikeAnEditor(join(root, "assets/a.png"), solidPng(32, 32, BLUE));
  await expectPixel(page, 300, 300, BLUE);
  // The tree shows only the element, like any other; the details are in Properties.
  await expect(elementRow(page, "img1")).not.toContainText("a.png");
  await elementRow(page, "img1").click();
  const properties = (await showing(page, page.getByTestId("image-properties")));
  await expect(field(page, "path")).toHaveValue("assets/a.png");
  await expect(properties.locator("[data-file-status]")).toHaveText(/^↻ reloaded \d+s ago$/);

  // The last step to undo is still placing the image.
  await page.keyboard.press("Escape");
  await page.locator("[data-testid=slide-canvas]").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("Control+z");
  await expect(elementRow(page, "img1")).toHaveCount(0);
  await editor.stop();
});

test("a removed image keeps its last version and raises the problem count", async ({ page }) => {
  const root = projectWithPng();
  const editor = await launch(root);
  await open(page, editor);
  await run(page, 'Image("assets/a.png", x=100, y=100, w=400, h=400)');
  await expectPixel(page, 300, 300, RED);
  await expect(page.getByTestId("problem-count")).toHaveCount(0);

  rmSync(join(root, "assets/a.png"));
  await expect(page.getByTestId("problem-count")).toHaveText("1", { timeout: 10_000 });
  await elementRow(page, "img1").click();
  await showing(page, page.getByTestId("image-problem"));
  await expect(page.getByTestId("image-problem")).toHaveText("a.png cannot be found.");
  await expectPixel(page, 300, 300, RED);

  saveLikeAnEditor(join(root, "assets/a.png"), solidPng(32, 32, BLUE));
  await expectPixel(page, 300, 300, BLUE);
  await expect(page.getByTestId("problem-count")).toHaveCount(0);
  await editor.stop();
});
