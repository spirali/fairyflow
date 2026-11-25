import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { launch, open, tempProject } from "./support/editor";
import { log, run } from "./support/timeline";

// Feature 014: the palette's export entries run the console's export functions.

async function runFromPalette(page: Page, action: string, text: string) {
  await page.getByTestId("commands").click();
  const palette = page.getByTestId("command-palette");
  await palette.getByLabel("Command").fill(text);
  await expect(palette.locator('[role="option"]').first()).toHaveAttribute("data-action", action);
  await page.keyboard.press("Enter");
  await expect(palette).toHaveCount(0);
}

test("Export package echoes export_package() and reports what it wrote", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=200, h=100)");
  await runFromPalette(page, "export_package", "export_package");
  await expect(log(page)).toContainText("export_package()");
  await expect(log(page)).toContainText(/exported 1 scene, 2 stops to .*\.ff2pkg \(\d+\.\d MB\)/);
  await expect(log(page)).not.toContainText("Traceback");
  await editor.stop();
});

test("Export PDF echoes export_pdf() and reports its pages", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, "Rect(x=100, y=100, w=200, h=100)");
  await runFromPalette(page, "export_pdf", "export_pdf");
  await expect(log(page)).toContainText("export_pdf()");
  await expect(log(page)).toContainText(/exported 2 pages to .*\.pdf \(\d+\.\d MB\)/);
  await expect(log(page)).not.toContainText("Traceback");
  await editor.stop();
});
