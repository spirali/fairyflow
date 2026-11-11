import { expect, type Page, test } from "@playwright/test";
import { echoCount, expectEcho, field, panelRow, run, selectInTree, start, typeInRow, undo, value } from "./support/panel";

// Quickstart §6 (User Story 6): a group's layout from the panel.

const section = (page: Page) => page.getByTestId("group-section");

async function column(page: Page) {
  await run(page, "col = Column(Rect(w=200, h=50), Rect(w=100, h=50), Rect(w=150, h=50), gap=10)");
  await selectInTree(page, "column1");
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

test("turning a direction on over related children offers Undo", async ({ page }) => {
  const editor = await start(page);
  await run(page, "a = Rect(100, 100, 50, 50)\nb = Rect(0, 0, 50, 50)\nb.left = a.right + (20, 0)\ng = Group(a, b)");
  await selectInTree(page, "group1");
  await section(page).getByTestId("group-direction").getByText("column").click();
  await expect(page.getByText(/removed the relation of 1 element/)).toBeVisible();
  await editor.stop();
});

test("children reorder by dragging and select on click", async ({ page }) => {
  const editor = await start(page);
  await column(page);
  const children = section(page).getByTestId("group-children");
  const last = children.locator('[data-child-row="rect3"]');
  const first = children.locator('[data-child-row="rect1"]');
  await last.dragTo(first, { targetPosition: { x: 10, y: 2 } });
  await expectEcho(page, "column1.move_child(rect3, 0)");
  await expect(await value(page, "[e.id for e in col.children]")).toHaveText("['rect3', 'rect1', 'rect2']");
  await children.locator('[data-child-row="rect2"]').click();
  await expect(page.getByTestId("panel-title")).toHaveText("rect2");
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

test("a width in a sized group switches to fill and to a fraction", async ({ page }) => {
  const editor = await start(page);
  await run(page, "g = Group(Rect(w=100, h=50), w=600, h=300, x=0, y=0)");
  await selectInTree(page, "rect1");
  await panelRow(page, "w").getByTestId("unit-w").selectOption("fill");
  await expectEcho(page, 'rect1.w = "fill"');
  // fill is rel(1), so choosing relative only shows the fraction, starting at 1.
  await panelRow(page, "w").getByTestId("unit-w").selectOption("relative");
  const fraction = panelRow(page, "w").getByTestId("field-w-fraction");
  await fraction.click();
  await fraction.press("Control+a");
  await fraction.pressSequentially("0.5");
  await fraction.press("Enter");
  await expectEcho(page, "rect1.w = rel(0.5)");
  await expect(await value(page, "g.children[0].right.x - g.children[0].left.x")).toHaveText("300");
  await editor.stop();
});
