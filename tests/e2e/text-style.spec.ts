import { expect } from "@playwright/test";
import { test } from "./support/test";
import { expectEcho, panelRow, run, selectInTree, showing, start, typeInRow, undo, value } from "./support/panel";

// Feature 015, US1: a text's whole style is editable in the panel, one echoed undo step each.

test("weight and italic are edited in the panel and echoed", async ({ page }) => {
  await start(page);
  await run(page, "t = Text('Hello', x=100, y=100)\nc = Code('fn main() {}', language='rust', x=100, y=400)");
  await selectInTree(page, "text1");

  await typeInRow(page, "weight", "800");
  await expectEcho(page, "text1.weight = 800");
  await expect(await value(page, "t.weight")).toHaveText("800");

  const italic = panelRow(page, "italic").getByRole("switch");
  await (await showing(page, italic)).click();
  await expectEcho(page, "text1.italic = True");
  await expect(await value(page, "t.italic")).toHaveText("True");

  await undo(page);
  await expect(await value(page, "t.italic")).toHaveText("False");
  await undo(page);
  await expect(await value(page, "t.weight")).toHaveText("400");

  await selectInTree(page, "code1");
  for (const member of ["font", "size", "weight", "italic", "color", "theme"]) {
    await expect(await showing(page, panelRow(page, member))).toHaveCount(1);
  }
});
