import { expect } from "@playwright/test";
import { test } from "./support/test";
import { log, panelRow, rowError, run, selectInTree, start, typeInRow } from "./support/panel";

// Feature 015, US2: a font typed into the panel that cannot be found is shown at the field, not
// next to the console (FR-016, FR-017, SC-007).

test("a missing font is reported at the font field, and only there", async ({ page }) => {
  await start(page);
  await run(page, "t = Text('Hello', x=100, y=100)");
  await selectInTree(page, "text1");

  await typeInRow(page, "font", "Nonexistent Sans");
  await expect(rowError(page, "font")).toHaveText('The font "Nonexistent Sans" was not found.');
  await page.waitForTimeout(500);
  await expect(page.getByRole("status").filter({ hasText: "Nonexistent" })).toHaveCount(0);
  await expect(log(page).getByText("was not found")).toHaveCount(0);

  await typeInRow(page, "font", "sans-serif");
  await expect(panelRow(page, "font").getByTestId("field-error")).toHaveCount(0);
});
