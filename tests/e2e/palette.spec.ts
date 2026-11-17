import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { click, drag, launch, open } from "./support/editor";
import { echoCount, run, selectInTree, value } from "./support/panel";
import { chooseTool } from "./support/tools";

test.use({ viewport: { width: 1600, height: 1000 } });

const palette = (page: Page) => page.getByTestId("command-palette");

test("the palette finds actions by console name and label, and shows reasons", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.getByTestId("slide").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("Control+k");
  await expect(palette(page)).toBeVisible();
  await palette(page).getByLabel("Command").fill("grid");
  await expect(palette(page).locator('[role="option"]').first()).toHaveAttribute("data-action", "grid");
  await palette(page).getByLabel("Command").fill("col");
  await expect(palette(page).locator('[data-action="wrap.column"]')).toBeVisible();
  // Nothing is selected, so wrapping is refused with its reason.
  await expect(palette(page).locator('[data-action="wrap.column"]')).toHaveAttribute("aria-disabled", "true");
  await expect(palette(page).locator('[data-action="wrap.column"]')).toContainText("Select two or more");
  await palette(page).getByLabel("Command").fill("Ellipse(");
  await page.keyboard.press("Enter");
  await expect(palette(page)).toHaveCount(0);
  await expect(page.locator('[data-tool="ellipse"]')).toHaveAttribute("aria-pressed", "true");
  await page.getByTestId("commands").click();
  await expect(palette(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await editor.stop();
});

async function elements(page: Page): Promise<string> {
  return (await (await value(page, "len(scene.all_elements)")).textContent()) ?? "";
}

/** One action: exactly one new echo, and one Ctrl+Z restores the element count (SC-005). */
async function oneStepOneEcho(page: Page, name: string, act: () => Promise<void>) {
  const echoes = await echoCount(page);
  const before = await elements(page);
  await act();
  await expect.poll(() => echoCount(page), { message: `${name}: one echo` }).toBe(echoes + 1);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("Control+z");
  await expect.poll(() => elements(page), { message: `${name}: one undo step` }).toBe(before);
  await page.keyboard.press("Control+Shift+z");
}

test("every tool and layout action is one undo step with one echo (SC-005)", async ({ page }) => {
  test.setTimeout(120_000);
  const editor = await launch();
  await open(page, editor);
  const tools: [string, string, () => Promise<void>][] = [
    ["rectangle", "r", () => drag(page, [100, 100], [200, 160])],
    ["ellipse", "e", () => drag(page, [300, 100], [400, 160])],
    ["line", "l", () => drag(page, [500, 100], [600, 160])],
    ["arrow", "a", () => drag(page, [700, 100], [800, 160])],
  ];
  for (const [name, key, act] of tools) {
    await oneStepOneEcho(page, name, async () => {
      await chooseTool(page, key);
      await act();
    });
  }
  await oneStepOneEcho(page, "path", async () => {
    await chooseTool(page, "p");
    await click(page, 900, 100);
    await click(page, 1000, 160);
    await page.keyboard.press("Enter");
  });
  for (const [name, key] of [
    ["text", "t"],
    ["code", "c"],
  ]) {
    await oneStepOneEcho(page, name, async () => {
      await chooseTool(page, key);
      await click(page, 1100, 100);
      await expect(page.getByTestId("markup-text").locator(".cm-content")).toBeFocused();
      await page.keyboard.type("Hi");
      await page.keyboard.press("Escape");
    });
  }

  await run(page, "Rect(x=100, y=500, w=80, h=60); Rect(x=100, y=650, w=80, h=60); Rect(x=300, y=500, w=80, h=60)");
  const [a, b, c] = ["rect2", "rect3", "rect4"];
  await oneStepOneEcho(page, "wrap in column", async () => {
    await selectInTree(page, a, b);
    await page.keyboard.press("Control+g");
    await page.getByTestId("group-menu").locator('[data-action="wrap.column"]').click();
  });
  await oneStepOneEcho(page, "group", async () => {
    await selectInTree(page, a, c);
    await page.keyboard.press("Control+g");
    await page.getByTestId("group-menu").locator('[data-action="group"]').click();
  });
  await oneStepOneEcho(page, "arrange in grid", async () => {
    await selectInTree(page, a, b, c);
    await page.getByTestId("strip-grid").click();
    await page.getByRole("button", { name: "Apply" }).click();
  });
  await run(page, "cue(); cue(); cue()");
  await oneStepOneEcho(page, "stagger births", async () => {
    await selectInTree(page, a, b, c);
    await page.getByTestId("strip-stagger").click();
    await page.getByLabel("From segment").selectOption("1");
    await page.getByRole("button", { name: "Apply" }).click();
  });
  await editor.stop();
});
