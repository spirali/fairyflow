import { showing } from "./support/panel";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./support/test";
import { elementRow, expectPixel, launch, open, screen } from "./support/editor";
import { Programs, RED, log, projectWithPng, run } from "./support/files";

test("a double-click opens an image in its program and the row says so", async ({ page }) => {
  const programs = new Programs();
  programs.add("krita");
  const root = projectWithPng();
  const editor = await launch(root, programs.environment(join(root, "..", "config")));
  await open(page, editor);
  await run(page, 'Image("assets/a.png", x=100, y=100, w=400, h=400)');
  await expectPixel(page, 300, 300, RED);

  const at = await screen(page, 300, 300);
  await page.mouse.dblclick(at.x, at.y);
  await expect.poll(() => programs.calls()).toEqual([[join(root, "assets/a.png")]]);
  await expect(log(page)).toContainText("img1.edit()");
  const status = (await showing(page, page.getByTestId("image-properties"))).locator("[data-file-status]");
  await expect(status).toHaveText("● Editing in Krita");

  // Opening it again while it runs only says so, next to the element.
  await page.mouse.dblclick(at.x, at.y);
  await expect(page.getByTestId("element-message")).toHaveText("a.png is already open in krita.");
  expect(programs.calls()).toHaveLength(1);

  programs.quit();
  await expect(status).toHaveCount(0);
  programs.resume();

  // Properties opens it too.
  await elementRow(page, "img1").click();
  await page.getByTestId("open-in-program").click();
  await expect.poll(() => programs.calls()).toHaveLength(2);
  programs.quit();
  await editor.stop();
});

test("a program that cannot start is reported next to the element", async ({ page }) => {
  const programs = new Programs();
  const root = projectWithPng();
  const editor = await launch(root, programs.environment(join(root, "..", "config")));
  await open(page, editor);
  await run(page, 'Image("assets/a.png", x=100, y=100, w=400, h=400)');
  await expectPixel(page, 300, 300, RED);
  await elementRow(page, "img1").click();
  await showing(page, page.getByTestId("open-in-program"));
  await expect(page.getByTestId("open-in-program")).toHaveText("Open in Krita");
  await page.getByTestId("open-in-program").click();
  await expect(page.getByTestId("element-message")).toHaveText(
    "Could not start krita: it was not found",
  );
  await editor.stop();
});

test("a program the project names is started only once allowed", async ({ page }) => {
  const programs = new Programs();
  programs.add("draw");
  const root = projectWithPng();
  const editor = await launch(root, programs.environment(join(root, "..", "config")));
  await open(page, editor);
  await run(page, 'project.editors = {"png": ["draw", "--fast"]}');
  await run(page, 'Image("assets/a.png", x=100, y=100, w=400, h=400)');
  await expectPixel(page, 300, 300, RED);
  const at = await screen(page, 300, 300);

  await page.mouse.dblclick(at.x, at.y);
  await expect(page.getByTestId("confirm-program-command")).toHaveText("draw --fast");
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByTestId("element-message")).toHaveText("draw was not started.");
  expect(programs.calls()).toHaveLength(0);

  await page.mouse.dblclick(at.x, at.y);
  await page.getByRole("button", { name: "Allow" }).click();
  await expect.poll(() => programs.calls()).toEqual([["--fast", join(root, "assets/a.png")]]);
  programs.quit();
  await expect((await showing(page, page.getByTestId("image-properties"))).locator("[data-file-status]")).toHaveCount(0);
  programs.resume();

  // Remembered: no question the next time.
  await page.mouse.dblclick(at.x, at.y);
  await expect.poll(() => programs.calls()).toHaveLength(2);
  await expect(page.getByTestId("confirm-program")).toHaveCount(0);
  programs.quit();
  await editor.stop();
});
