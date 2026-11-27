import { expect } from "@playwright/test";
import { test } from "./support/test";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { open } from "./support/editor";
import { launch, tempProject } from "./support/launch";
import { expectEcho, field, panelRow, run, selectInTree, showing, value } from "./support/panel";

// Feature 015, US3: project colors in every color field's dropdown, followed by elements.

function projectWithColors(): string {
  const root = tempProject();
  mkdirSync(join(root, "scenes"), { recursive: true });
  writeFileSync(
    join(root, "scenes/a.json"),
    JSON.stringify({ schema_version: 9, id: "aaaa", elements: [] }),
  );
  writeFileSync(
    join(root, "project.toml"),
    'schema_version = 9\nresolution = [1920, 1080]\nscenes = ["a"]\n\n[constants]\naccent = { color = "orange" }\nmuted = { color = "#a8a4c8" }\n',
  );
  return root;
}

test("a project color is picked from the dropdown in two clicks and followed", async ({ page }) => {
  const root = projectWithColors();
  const editor = await launch(root);
  await open(page, editor);
  await run(page, "r = Rect(x=100, y=100)");
  await selectInTree(page, "rect1");

  const menu = page.getByTestId("palette-fill");
  await (await showing(page, menu)).click();
  await expect(page.getByTestId("palette-entry-muted")).toBeVisible();
  await page.getByTestId("palette-entry-accent").click();
  await expectEcho(page, 'rect1.fill = "accent"');
  await expect(field(page, "fill")).toHaveValue("accent");
  await expect(panelRow(page, "fill").getByTestId("swatch-fill")).toHaveCSS(
    "background-color",
    "rgb(255, 165, 0)",
  );

  // Changing the color in project.toml recolors the element; it still refers to accent.
  const manifest = join(root, "project.toml");
  writeFileSync(manifest, readFileSync(manifest, "utf8").replace('"orange"', '"#3366ff"'));
  await expect(panelRow(page, "fill").getByTestId("swatch-fill")).toHaveCSS(
    "background-color",
    "rgb(51, 102, 255)",
    { timeout: 10_000 },
  );
  await expect(await value(page, "r.fill")).toHaveText("accent");
});
