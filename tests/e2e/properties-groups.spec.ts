import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { echoCount, expectEcho, field, panelRow, run, selectInTree, showTab, start, typeInRow, undo, value } from "./support/panel";

// Quickstart §6 (User Story 6): a group's layout from the panel.

const section = (page: Page) => page.getByTestId("group-section");

async function column(page: Page) {
  await run(page, "col = Column(Rect(w=200, h=50), Rect(w=100, h=50), Rect(w=150, h=50), gap=10)");
  await selectInTree(page, "column1");
  await showTab(page, "layout");
  await expect(section(page)).toBeVisible();
}

test("direction, gap, size, padding and alignment, one undo step each", async ({ page }) => {
  const editor = await start(page);
  await column(page);
  const before = await echoCount(page);
  await section(page).getByTestId("group-direction").getByText("row").click();
  await expectEcho(page, 'column1.direction = "row"');
  await typeInRow(page, "gap", "40");
  await expectEcho(page, "column1.gap = 40");
  await section(page).locator('[data-member="w"]').getByTestId("switch-w").click();
  await expect.poll(async () => (await value(page, "col.w")).textContent()).not.toBe("None");
  await section(page).locator('[data-member="w"]').getByTestId("field-w").click();
  await section(page).locator('[data-member="w"]').getByTestId("field-w").press("Control+a");
  await section(page).locator('[data-member="w"]').getByTestId("field-w").pressSequentially("1200");
  await section(page).locator('[data-member="w"]').getByTestId("field-w").press("Enter");
  await expectEcho(page, "column1.w = 1200");
  await section(page).locator('[data-member="h"]').getByTestId("switch-h").click();
  await typeInRow(page, "padding", "20");
  await expectEcho(page, "column1.padding = 20");
  await section(page).getByTestId("group-align").locator('[data-anchor="left"]').click();
  await expectEcho(page, "column1.align = (0, 0.5)");
  expect(await echoCount(page)).toBe(before + 7);
  await undo(page);
  await expect(await value(page, "col.align")).toHaveText("(0.5, 0.5)");
  await section(page).locator('[data-member="w"]').getByTestId("switch-w").click();
  await expectEcho(page, "column1.w = None");
  await editor.stop();
});

test("turning a direction on over bound children offers Undo", async ({ page }) => {
  const editor = await start(page);
  await run(page, "a = Rect(100, 100, 50, 50)\nb = Rect(0, 0, 50, 50)\nb.x = a.ref.right + 20\ng = Group(a, b)");
  await selectInTree(page, "group1");
  await showTab(page, "layout");
  await section(page).getByTestId("group-direction").getByText("column").click();
  await expect(page.getByText(/removed the binding of 1 element/i)).toBeVisible();
  await editor.stop();
});

test("a column's Layout tab has no children list, and Stagger births stays", async ({ page }) => {
  // Feature 012, FR-017: children are selected and reordered in the element tree.
  const editor = await start(page);
  await column(page);
  await expect(page.getByTestId("group-children")).toHaveCount(0);
  await expect(page.getByTestId("children-stagger")).toBeEnabled();
  await page.getByTestId("children-stagger").click();
  await expect(page.getByTestId("stagger-popover")).toBeVisible();
  await editor.stop();
});

test("a child of a row or column shows how it is placed and aligns across", async ({ page }) => {
  const editor = await start(page);
  await column(page);
  await selectInTree(page, "rect2");
  await expect(field(page, "x")).toHaveAttribute("readonly", "");
  const across = page.getByTestId("cross-axis");
  await across.getByText("end").click();
  await expectEcho(page, "rect2.align_to(x=1)");
  await across.getByText("group").click();
  await expectEcho(page, "rect2.align_self = None");
  await editor.stop();
});

test("a child of a row can stretch across it", async ({ page }) => {
  // Feature 022: the shorter child takes the height of the taller one.
  const editor = await start(page);
  await run(page, "row = Row(Rect(w=100, h=40), Rect(w=100, h=10), gap=10)");
  await selectInTree(page, "rect2");
  // Every choice shows whole, at the panel's default width and at its narrowest (feature 025).
  const across = page.getByTestId("cross-axis");
  const hidden = () => across.evaluate((el) => el.scrollWidth - el.clientWidth);
  await expect(across).toBeVisible();
  expect(await hidden()).toBe(0);
  const edge = (await page.getByTestId("edge-properties").boundingBox())!;
  await page.mouse.move(edge.x, edge.y + 100);
  await page.mouse.down();
  await page.mouse.move(edge.x + 200, edge.y + 100, { steps: 5 });
  await page.mouse.up();
  await expect.poll(async () => (await page.getByTestId("properties-panel").boundingBox())!.width).toBeLessThan(230);
  expect(await hidden()).toBe(0);
  await across.getByText("stretch").click();
  await expectEcho(page, 'rect2.h = "fill"');
  await expect(await value(page, "rect2.h")).toHaveText("40");
  await editor.stop();
});

test("a width in a sized group can be an expression of the room it has", async ({ page }) => {
  const editor = await start(page);
  await run(page, "g = Group(Rect(w=100, h=50), w=600, h=300, x=0, y=0)");
  await selectInTree(page, "rect1");
  await typeInRow(page, "w", "=fill / 2");
  await expectEcho(page, 'rect1.w = expr("fill / 2")');
  await expect(await value(page, "g.children[0].right - g.children[0].left")).toHaveText("300");
  await editor.stop();
});
