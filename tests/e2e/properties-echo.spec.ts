import { expect, type Page, test } from "@playwright/test";
import { echoCount, field, panelRow, run, selectInTree, start, undo, value } from "./support/panel";

// SC-006: every panel control makes exactly one echo and one undo step, and undo restores the
// document as it was.

async function documentText(page: Page): Promise<string> {
  return (await (await value(page, "repr([scene._ctx.doc.element_json(scene.id, e) for e in scene._ctx.doc.all_element_ids(scene.id)])")).textContent()) ?? "";
}

async function oneStep(page: Page, select: string[], action: () => Promise<void>) {
  await selectInTree(page, ...select);
  const snapshot = await documentText(page);
  const before = await echoCount(page);
  await action();
  await expect.poll(() => echoCount(page)).toBe(before + 1);
  await page.waitForTimeout(150);
  expect(await echoCount(page)).toBe(before + 1);
  await undo(page);
  await expect.poll(() => documentText(page)).toBe(snapshot);
}

async function popover(page: Page) {
  const open = page.getByTestId("relation-popover");
  if (!(await open.isVisible())) await page.getByTestId("relation-position").click();
  await expect(open).toBeVisible();
  return open;
}

async function type(page: Page, scope: ReturnType<Page["locator"]>, text: string) {
  await scope.click();
  await scope.press("Control+a");
  await scope.pressSequentially(text);
  await scope.press("Enter");
}

test("every control is one echo and one undo step", async ({ page }) => {
  test.setTimeout(120_000);
  const editor = await start(page);
  await run(
    page,
    [
      "r = Rect(x=100, y=100, w=200, h=100)",
      "s = Rect(x=500, y=100)",
      "t = Rect(x=900, y=300)",
      "label = Text('Hi')",
      "label.left = r.right + (10, 0)",
      "a = Arrow((100, 700), (400, 700))",
      "col = Column(Rect(w=100, h=40), Rect(w=60, h=40), Rect(w=80, h=40), x=1400, y=500)",
      "g = Group(Rect(w=100, h=50), w=600, h=300, x=600, y=600)",
      "cue()",
      "r.key(y=100, at=0, segment=2)",
      "r.key(y=300, at=1, segment=2)",
    ].join("\n"),
  );
  await run(page, "playhead.go(2, 0.5)");

  const steps: [string, string[], () => Promise<void>][] = [
    ["number", ["rect2"], () => type(page, field(page, "w"), "250")],
    ["color", ["rect2"], () => type(page, field(page, "fill"), "#00ff00")],
    ["length unit", ["rect7"], () => panelRow(page, "w").getByTestId("unit-w").selectOption("fill")],
    ["switch", ["rect2"], () => panelRow(page, "stroke").getByTestId("switch-stroke").click()],
    ["choice", ["arrow1"], () => field(page, "start_head").selectOption("dot")],
    [
      "marker clear",
      ["rect1"],
      async () => {
        await panelRow(page, "y").getByTestId("marker-y").click({ button: "right" });
        await page.getByTestId("clear-track-y").click();
      },
    ],
    [
      "relation anchor",
      ["text1"],
      async () => (await popover(page)).locator('[data-anchor="bottom"]').click(),
    ],
    ["relation offset", ["text1"], async () => type(page, (await popover(page)).getByTestId("relation-offset-dx"), "30")],
    ["expression", ["text1"], async () => type(page, (await popover(page)).getByTestId("relation-expression"), "rect2.left")],
    ["bake", ["text1"], async () => (await popover(page)).getByTestId("relation-bake").click()],
    ["lifetime menu", ["rect3"], () => page.getByTestId("lifetime-born").selectOption("1")],
    ["born here", ["rect3"], () => page.getByTestId("born-here").click()],
    ["dies here", ["rect3"], () => page.getByTestId("dies-here").click()],
    ["fade", ["rect3"], () => type(page, page.getByTestId("fade-in"), "0.4")],
    ["group direction", ["column1"], () => page.getByTestId("group-direction").getByText("row").click()],
    ["group padding", ["group1"], () => type(page, field(page, "padding"), "10")],
    ["group align", ["group1"], () => page.getByTestId("group-align").locator('[data-anchor="top_left"]').click()],
    ["child align", ["rect5"], () => page.getByTestId("cross-axis").getByText("end").click()],
    [
      "child reorder",
      ["column1"],
      () =>
        page
          .getByTestId("group-children")
          .locator('[data-child-row="rect6"]')
          .dragTo(page.getByTestId("group-children").locator('[data-child-row="rect4"]'), {
            targetPosition: { x: 10, y: 2 },
          }),
    ],
  ];
  for (const [name, select, action] of steps) {
    await test.step(name, () => oneStep(page, select, action));
    await page.keyboard.press("Escape");
  }

  await test.step("strip", async () => {
    await oneStep(page, ["rect2", "rect3"], () => page.getByTestId("strip-top").click());
  });
  await editor.stop();
});
