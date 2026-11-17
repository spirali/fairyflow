import { field, showing } from "./support/panel";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./support/test";
import { elementRow, launch, open, tempProject } from "./support/editor";
import { Programs, log } from "./support/files";

test("the New drawing dialog creates a named image, opens it, and undoes in one step", async ({
  page,
}) => {
  const programs = new Programs();
  programs.add("krita");
  const root = tempProject();
  const editor = await launch(root, programs.environment(join(root, "..", "config")));
  await open(page, editor);

  await page.getByTestId("new-drawing").click();
  const dialog = page.getByTestId("new-drawing-dialog");
  await expect(dialog.getByLabel("Width")).toHaveValue("400");
  await expect(dialog.getByLabel("Height")).toHaveValue("300");
  await dialog.getByLabel("Name", { exact: true }).fill("bird");
  await expect(page.getByTestId("new-drawing-file")).toHaveText("File: assets/bird.kra");
  await page.keyboard.press("Enter");

  await expect(dialog).toHaveCount(0);
  const file = join(root, "assets/bird.kra");
  await expect(elementRow(page, "img1")).toHaveAttribute("data-selected", "true");
  await expect(elementRow(page, "img1")).toContainText("bird");
  await expect(log(page)).toContainText('Drawing("bird", w=400, h=300)');
  await expect.poll(() => programs.calls()).toEqual([[file]]);
  await showing(page, page.getByTestId("image-properties"));
  await expect(field(page, "path")).toHaveValue("assets/bird.kra");
  await expect((await showing(page, page.getByTestId("image-properties"))).locator("[data-file-status]")).toHaveText(
    "● Editing in Krita",
  );

  // A used name is refused in the dialog, which stays open.
  await page.getByTestId("new-drawing").click();
  await dialog.getByLabel("Name", { exact: true }).fill("bird");
  await dialog.getByRole("button", { name: "Create" }).click();
  await expect(page.getByTestId("new-drawing-error")).toHaveText('the name "bird" is already used');
  await expect(dialog).toBeVisible();

  // Without a name, the file is numbered.
  await dialog.getByLabel("Name", { exact: true }).fill("");
  await dialog.getByLabel("Width").fill("200");
  await dialog.getByRole("button", { name: "Create" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(log(page)).toContainText("Drawing(w=200, h=300)");
  expect(existsSync(join(root, "assets/drawing1.kra"))).toBe(true);

  await page.keyboard.press("Control+z");
  await page.keyboard.press("Control+z");
  await expect(elementRow(page, "img1")).toHaveCount(0);
  expect(existsSync(file)).toBe(true);
  programs.quit();
  await editor.stop();
});

test("Escape closes the dialog without creating anything", async ({ page }) => {
  const root = tempProject();
  const editor = await launch(root);
  await open(page, editor);
  await page.getByTestId("new-drawing").click();
  await page.getByTestId("new-drawing-dialog").getByLabel("Name", { exact: true }).fill("bird");
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("new-drawing-dialog")).toHaveCount(0);
  expect(existsSync(join(root, "assets"))).toBe(false);
  await editor.stop();
});
