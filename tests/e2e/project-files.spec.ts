import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { launch, open, tempProject } from "./support/editor";
import { run, value } from "./support/panel";

// Feature 012, User Story 4: project.toml and prologue.py edited in the editor (quickstart §5).

const modal = (page: Page) => page.getByTestId("project-file-editor");
const text = (page: Page) => modal(page).locator(".cm-content");

async function replaceAll(page: Page, from: string, to: string) {
  const current = (await text(page).innerText()).replace(/ /g, " ");
  await text(page).click();
  await page.keyboard.press("Control+a");
  await page.keyboard.insertText(current.replace(from, to));
}

test("project settings change, apply at once and undo; bad values are refused", async ({ page }) => {
  const root = tempProject();
  const editor = await launch(root);
  await open(page, editor);
  await page.getByTestId("project-settings").click();
  await expect(modal(page)).toHaveAttribute("data-file", "settings");
  await expect(text(page)).toContainText("resolution = [1920, 1080]");

  // Not valid: the line is shown, nothing is written.
  const before = readFileSync(join(root, "project.toml"), "utf8");
  await replaceAll(page, "resolution = [1920, 1080]", "resolution = ");
  await expect(modal(page).getByTestId("project-file-dirty")).toBeVisible();
  await modal(page).getByTestId("project-file-save").click();
  await expect(modal(page).getByTestId("project-file-error")).toContainText("Line ");
  expect(readFileSync(join(root, "project.toml"), "utf8")).toBe(before);

  await replaceAll(page, "resolution = ", "resolution = [1280, 720]");
  await page.keyboard.press("Control+s");
  await expect(modal(page)).toHaveCount(0);
  await expect(await value(page, "project.resolution")).toHaveText("(1280, 720)");
  await run(page, "undo()");
  await expect(await value(page, "project.resolution")).toHaveText("(1920, 1080)");
  await editor.stop();
});

test("a change made outside the editor is not overwritten without asking", async ({ page }) => {
  const root = tempProject();
  const editor = await launch(root);
  await open(page, editor);
  await page.getByTestId("project-settings").click();
  await expect(text(page)).toContainText("resolution");
  const outside = `# edited elsewhere\n${readFileSync(join(root, "project.toml"), "utf8")}`;
  writeFileSync(join(root, "project.toml"), outside);
  await text(page).click();
  await page.keyboard.press("Control+End");
  await page.keyboard.insertText("\n# mine\n");
  await modal(page).getByTestId("project-file-save").click();
  await expect(modal(page).getByTestId("project-file-conflict")).toBeVisible();
  expect(readFileSync(join(root, "project.toml"), "utf8")).toBe(outside);
  await modal(page).getByTestId("project-file-overwrite").click();
  await expect(modal(page)).toHaveCount(0);
  expect(readFileSync(join(root, "project.toml"), "utf8")).toContain("# mine");
  await editor.stop();
});

test("a saved prologue runs once the project is trusted; closing with changes asks first", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await page.getByTestId("edit-prologue").click();
  await expect(modal(page)).toHaveAttribute("data-file", "prologue");
  await text(page).click();
  await page.keyboard.insertText("def hi():\n    return 1\n");
  // The project has no code yet, so nothing says it is trusted: the new file is asked about.
  await modal(page).getByTestId("project-file-save").click();
  await expect(modal(page)).toHaveCount(0);
  await page.getByTestId("trust-question").getByRole("button", { name: "Trust and run" }).click();
  await expect(await value(page, "hi()")).toHaveText("1");

  // Trusted now: the next save runs by itself.
  await run(page, "project.edit_prologue()");
  await replaceAll(page, "return 1", "return 2");
  await page.getByRole("button", { name: "Save and run" }).click();
  await expect(modal(page)).toHaveCount(0);
  await expect(page.getByTestId("console-log")).toContainText("Reloaded prologue.py");
  await expect(await value(page, "hi()")).toHaveText("2");
  await expect(page.getByTestId("trust-question")).toHaveCount(0);

  await run(page, "project.edit_prologue()");
  await expect(text(page)).toContainText("def hi():");
  await text(page).click();
  await page.keyboard.insertText("# more\n");
  await modal(page).getByRole("button", { name: "Cancel" }).click();
  await expect(modal(page).getByTestId("project-file-discard")).toBeVisible();
  await modal(page).getByRole("button", { name: "Discard" }).click();
  await expect(modal(page)).toHaveCount(0);
  await editor.stop();
});
