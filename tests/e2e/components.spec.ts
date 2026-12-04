import { expect } from "@playwright/test";
import { test } from "./support/test";
import { click, drag, screen } from "./support/editor";
import { echoes, run, selectInTree, start, value } from "./support/panel";

// Feature 023: a programmable component on the canvas and in the panel. One editor for the file.

const STACK = `from typing import Annotated

@ff.component
def stack(c, items: list[str] = ["a", "b"], gap: Annotated[float, ff.range(0, 80)] = 10.0):
    y = 0
    for i, item in enumerate(items):
        c.add(Rect(w=c.w, h=40, name=f"cell{i}"), at=(0, y))
        y += 40 + gap
`;

test("a component is one object outside, locked inside, with one row per parameter", async ({ page }) => {
  const editor = await start(page);
  await run(page, STACK);
  await run(page, "s = Component(stack, x=200, y=200, w=300, h=400, items=['a', 'b', 'c'], name='s')");

  // T029: a click on a child selects the component.
  await click(page, 350, 220);
  await expect(page.getByTestId("panel-header")).toContainText("s");
  await expect(page.getByTestId("component-params")).toBeVisible();

  // A double-click enters it: the child shows read-only.
  const at = await screen(page, 350, 220);
  await page.mouse.dblclick(at.x, at.y);
  await expect(page.getByTestId("locked-by")).toContainText("s");

  // Dragging a child or pressing Delete inside says why and changes nothing.
  await drag(page, [350, 220], [420, 300]);
  await expect(page.getByRole("status").filter({ hasText: "changes only through its parameters" }).first()).toBeVisible();
  await page.keyboard.press("Delete");
  expect(await (await value(page, "[c.name for c in s.children]")).textContent()).toBe("['cell0', 'cell1', 'cell2']");

  // T054: one row per parameter, in declaration order, with the right editor.
  await selectInTree(page, "component1");
  const rows = page.getByTestId("component-params");
  await expect(rows.locator('[data-testid^="param-field-"]')).toHaveCount(2);
  const items = rows.getByTestId("param-field-items");
  const gap = rows.getByTestId("param-field-gap");
  await expect(items).toHaveJSProperty("tagName", "TEXTAREA");
  // The declared range holds on the number field.
  await expect(gap).toHaveAttribute("min", "0");
  await expect(gap).toHaveAttribute("max", "80");

  // The list editor sets the items, echoed as a console command.
  await items.fill("push\npop");
  await gap.click();
  await expect.poll(() => echoes(page)).toContain("component1.params.items = [\"push\", \"pop\"]");
  expect(await (await value(page, "s.params.items")).textContent()).toBe("['push', 'pop']");

  // Keying the gap from its name's menu, then removing that key the same way.
  await selectInTree(page, "component1");
  const params = page.getByTestId("component-params");
  await params.getByTestId("param-name-gap").click();
  await page.getByTestId("param-menu-add-key-gap").click();
  await expect.poll(() => echoes(page)).toContain("component1.params.gap.key(component1.params.gap.value)");
  expect(await (await value(page, "s.params.gap.definition()")).textContent()).toContain("Keys");
  await expect(params.getByLabel("on keyframe")).toBeVisible();
  await params.getByTestId("param-name-gap").click();
  await page.getByTestId("param-menu-remove-key-gap").click();
  await expect.poll(() => echoes(page)).toContain("component1.params.gap.remove_key(0, 1)");
  expect(await (await value(page, "s.params.gap.definition()")).textContent()).toContain("Const");

  // Set expression… puts `=` in the number field, ready for the expression.
  await params.getByTestId("param-name-gap").click();
  await page.getByTestId("param-menu-set-expression-gap").click();
  await expect(params.getByTestId("param-field-gap")).toBeFocused();
  await expect(params.getByTestId("param-field-gap")).toHaveValue("=");
  await editor.stop();
});
