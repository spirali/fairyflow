import { expect } from "@playwright/test";
import { click } from "./support/editor";
import { test } from "./support/test";
import { expectEcho, run, selectInTree, showTab, start, undo, value } from "./support/panel";

// Feature 017, User Story 2: variables on a group, from the panel.

test("a group's variables are added, edited, bound and removed from the panel", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Group(Rect(w=50, h=50, name='face'), name='clock', x=100, y=100)");
  await selectInTree(page, "group1");
  await showTab(page, "variables");
  await expect(page.getByTestId("variables-section")).toBeVisible();

  await page.getByTestId("add-variable").click();
  await page.getByTestId("variable-name").fill("hours");
  await page.getByTestId("variable-value").fill("3");
  await page.getByTestId("variable-create").click();
  await expectEcho(page, "group1.vars.hours = 3");
  await expect(page.getByTestId("variable-field-hours")).toHaveValue("3");

  // A value, then an expression that reads another variable.
  const field = page.getByTestId("variable-field-hours");
  await field.fill("4");
  await field.press("Enter");
  await expectEcho(page, "group1.vars.hours = 4");
  await run(page, "group1.vars.double = 1");
  await page.getByTestId("variable-field-double").fill("=hours * 2");
  await page.getByTestId("variable-field-double").press("Enter");
  await expect(page.getByTestId("variable-field-double")).toHaveValue("=hours * 2");
  await expect(await value(page, "group1.vars.double")).toHaveText("8");

  // A name that is not one is refused where it is typed.
  await page.getByTestId("add-variable").click();
  await page.getByTestId("variable-name").fill("1x");
  await page.getByTestId("variable-create").click();
  await expect(page.getByTestId("variable-form")).toContainText("not a name");

  await page.getByTestId("variable-remove-double").click();
  await expectEcho(page, "del group1.vars.double");
  await expect(page.getByTestId("variable-double")).toHaveCount(0);
  await undo(page);
  await expect(page.getByTestId("variable-double")).toHaveCount(1);
  await editor.stop();
});

test("a keyed variable has a timeline row", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Group(Rect(w=50, h=50), name='clock', x=100, y=100)");
  await run(page, "clock.vars.hours = 3");
  await run(page, "clock.vars.hours.key(3, at=0)");
  await run(page, "clock.vars.hours.key(6, at=1)");
  await selectInTree(page, "group1");
  await expect(page.locator('[data-track="group1.vars.hours"]')).toBeVisible();
  await editor.stop();
});

test("variables can be renamed in the panel, and the slide has its own", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Group(Rect(w=50, h=50), name='clock', x=100, y=100)");
  await run(page, "clock.vars.hours = 3; clock.children[0].x = clock.ref.vars.hours * 10");
  await selectInTree(page, "group1");
  await showTab(page, "variables");
  await page.getByTestId("variable-name-hours").dblclick();
  await page.getByTestId("variable-rename-hours").fill("hrs");
  await page.getByTestId("variable-rename-hours").press("Enter");
  await expectEcho(page, 'group1.vars.hours.rename("hrs")');
  await expect(page.getByTestId("variable-hrs")).toBeVisible();
  await expect(await value(page, "clock.children[0].definition('x')")).toHaveText("clock.vars.hrs * 10");

  // The selected slide's Variables tab.
  await run(page, "slide.vars.title = 'Intro'");
  await click(page, 1800, 1000);
  await page.getByTestId("slide-button").click();
  await expect(page.getByTestId("slide-variables")).toBeVisible();
  await page.getByTestId("slide-variables").getByTestId("add-variable").click();
  await page.getByTestId("slide-variables").getByTestId("variable-name").fill("count");
  await page.getByTestId("slide-variables").getByTestId("variable-value").fill("2");
  await page.getByTestId("slide-variables").getByTestId("variable-create").click();
  await expectEcho(page, "slide.vars.count = 2");
  await editor.stop();
});

test("a variable has a source glyph and a label menu for keys and expressions", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Group(Rect(w=50, h=50), name='clock', x=100, y=100)");
  await run(page, "group1.vars.hours = 3");
  await selectInTree(page, "group1");
  await showTab(page, "variables");
  const row = page.getByTestId("variable-hours");
  await expect(row).toHaveAttribute("data-source", "static");
  await page.getByTestId("variable-name-hours").click();
  await page.getByTestId("variable-menu-add-key-hours").click();
  await expectEcho(page, "group1.vars.hours.key(3)");
  await expect(row).toHaveAttribute("data-source", "on_key");
  await page.getByTestId("variable-name-hours").click();
  await page.getByTestId("variable-menu-remove-key-hours").click();
  await expect(row).toHaveAttribute("data-source", "static");

  // A computed variable shows its value, tinted, and `=` until it is unbound.
  await page.getByTestId("variable-name-hours").click();
  await page.getByTestId("variable-menu-set-expression-hours").click();
  await expect(page.getByTestId("variable-field-hours")).toBeFocused();
  await expect(page.getByTestId("variable-field-hours")).toHaveValue("=");
  await page.keyboard.type("2 + 3");
  await page.keyboard.press("Enter");
  await expect(row).toHaveAttribute("data-source", "bound");
  await page.getByTestId("variable-field-hours").press("Escape");
  await expect(page.getByTestId("variable-field-hours")).toHaveValue("5");
  await page.getByTestId("variable-name-hours").click();
  await page.getByTestId("variable-menu-unbind-hours").click();
  await expect(row).toHaveAttribute("data-source", "static");
  await editor.stop();
});

test("a keyed variable is edited by keying it at the playhead", async ({ page }) => {
  const editor = await start(page);
  await run(page, "Group(Rect(w=50, h=50), name='clock', x=100, y=100)");
  await run(page, "group1.vars.angle = 0\ngroup1.vars.angle.key(10, at=0)\ngroup1.vars.angle.key(50, at=1)");
  await selectInTree(page, "group1");
  await showTab(page, "variables");
  const field = page.getByTestId("variable-field-angle");
  await expect(field).toBeEnabled();
  await field.fill("20");
  await field.press("Enter");
  await expectEcho(page, "group1.vars.angle.key(20)");
  await expect(await value(page, "[k[2] for k in group1.vars.angle.keys]")).toHaveText("[20, 50]");
  await editor.stop();
});
