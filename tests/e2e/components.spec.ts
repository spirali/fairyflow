import { expect } from "@playwright/test";
import { test } from "./support/test";
import { click, drag, screen } from "./support/editor";
import { echoes, run, selectInTree, showTab, start, undo, value } from "./support/panel";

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
  // Inside the component the panel was on the child's Position tab, which a component has too,
  // so that tab stays open.
  await showTab(page, "parameters");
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

// Feature 035: a choice parameter is a dropdown; picking a value echoes and undoes.
test("a choice parameter shows a dropdown whose pick changes the children and undoes", async ({ page }) => {
  await start(page);
  await run(
    page,
    `from typing import Literal

@ff.component
def qubit(c, axis: Literal["", "x", "y", "z", "h"] = "x"):
    c.add(Rect(w=10, h=10, name=f"r_{axis or 'none'}"), at=(0, 0))
`,
  );
  await run(page, "s = Component(qubit, x=200, y=200, w=300, h=100, name='s')");
  await selectInTree(page, "component1");
  const axis = page.getByTestId("component-params").getByTestId("param-field-axis");
  await expect(axis).toHaveJSProperty("tagName", "SELECT");
  await expect(axis.locator("option")).toHaveText(["(none)", "x", "y", "z", "h"]);
  await axis.selectOption("z");
  await expect.poll(() => echoes(page)).toContain('component1.params.axis = "z"');
  expect(await (await value(page, "[c.name for c in s.children]")).textContent()).toBe("['r_z']");
  await undo(page);
  await expect.poll(async () => (await value(page, "[c.name for c in s.children]")).textContent()).toBe("['r_x']");
});

// Feature 035: what the generator reports is listed read-only after the parameters.
test("the panel lists a component's outputs read-only", async ({ page }) => {
  await start(page);
  await run(
    page,
    `@ff.component
def gate(c, angle: float = 90.0):
    c.add(Rect(w=10, h=10, name="r"), at=(0, 0))
    c.output("theta", angle)
`,
  );
  await run(page, "s = Component(gate, x=200, y=200, w=300, h=100, name='s', angle=45)");
  await selectInTree(page, "component1");
  const outputs = page.getByTestId("component-outputs");
  await expect(outputs).toBeVisible();
  await expect(outputs.getByTestId("output-theta")).toHaveText("45");
  await run(page, "s.params.angle = 60");
  await expect(outputs.getByTestId("output-theta")).toHaveText("60");
});

// Feature 035: carry a parameter from the previous segment through its name's menu.
test("a parameter is carried from the previous segment and uncarried through its name menu", async ({ page }) => {
  await start(page);
  await run(
    page,
    `@ff.component
def turn(c, theta: float = 0.0, angle: float = 90.0):
    c.add(Rect(w=10, h=10, name="r"), at=(0, 0))
    c.output("theta", theta + angle)
`,
  );
  await run(page, "s = Component(turn, x=200, y=200, w=300, h=100, name='s')");
  await selectInTree(page, "component1");
  const params = page.getByTestId("component-params");
  // `angle` is no output, so it cannot be carried.
  await params.getByTestId("param-name-angle").click();
  await expect(page.getByTestId("param-menu-carry-angle")).toBeDisabled();
  await page.keyboard.press("Escape");
  await params.getByTestId("param-name-theta").click();
  await page.getByTestId("param-menu-carry-theta").click();
  await expect.poll(() => echoes(page)).toContain(
    'component1.params.theta.carry = expr("self.outputs.previous.theta")',
  );
  await expect(params.getByTestId("param-carry-theta")).toContainText("self.outputs.previous.theta");
  await params.getByTestId("param-name-theta").click();
  await page.getByTestId("param-menu-remove-carry-theta").click();
  await expect.poll(() => echoes(page)).toContain("component1.params.theta.carry = None");
  await expect(params.getByTestId("param-carry-theta")).toHaveCount(0);
});
