import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { drag, launch, open, tempProject } from "./support/editor";
import { panelRow } from "./support/panel";
import { log, run, value } from "./support/timeline";

/** The end handle's centre in slide units. */
async function endHandle(page: Page) {
  const handle = page.locator('[data-handle="end"]');
  await expect(handle).toHaveCount(1);
  return {
    x: Number(await handle.getAttribute("cx")),
    y: Number(await handle.getAttribute("cy")),
  };
}

test("the A key picks the arrow tool and a click draws nothing", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await page.getByTestId("slide").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("a");
  await expect(page.getByTitle("Arrow (A)")).toHaveAttribute("aria-pressed", "true");
  await page.getByTestId("slide").click({ position: { x: 200, y: 200 } });
  await run(page, "print(len(scene.elements))");
  await expect(log(page).locator('[data-kind="output"]').last()).toHaveText("0");
});

async function slideClick(page: Page, x: number, y: number) {
  const box = (await page.getByTestId("slide").boundingBox())!;
  const scale = box.width / 1920;
  await page.mouse.click(box.x + x * scale, box.y + y * scale);
}

async function slideDoubleClick(page: Page, x: number, y: number) {
  const box = (await page.getByTestId("slide").boundingBox())!;
  const scale = box.width / 1920;
  await page.mouse.dblclick(box.x + x * scale, box.y + y * scale);
}

test("the pen draws a closed path and node editing changes it", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await page.getByTitle("Path (P)").click();
  await expect(page.getByTestId("canvas-hint")).toContainText("pen");
  await slideClick(page, 400, 300);
  await slideClick(page, 800, 300);
  await slideClick(page, 600, 700);
  await slideClick(page, 402, 302);
  await expect(log(page)).toContainText("Path([(0, 0), (400, 0), (200, 400)], closed=True, x=400, y=300)");

  await page.getByTitle("Select (V)").click();
  // Feature 012: a double-click on a path switches to the node tool.
  await slideDoubleClick(page, 600, 700);
  await expect(page.getByTitle("Node tool (N)")).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByTestId("canvas-hint")).toContainText("nodes");
  await expect(page.getByTestId("node-overlay")).toHaveAttribute("data-node-count", "3");

  await drag(page, [800, 300], [850, 250]);
  await expect(log(page)).toContainText("path1.nodes[1].move(50, -50)");

  await page.keyboard.press("s");
  await expect(log(page)).toContainText("path1.nodes[1].smooth = True");
  await page.keyboard.press("Delete");
  await expect(log(page)).toContainText("path1.delete_node(1)");

  await page.keyboard.press("Escape");
  await expect(page.getByTestId("canvas-hint")).toHaveCount(0);
  await expect(page.getByTitle("Select (V)")).toHaveAttribute("aria-pressed", "true");
  await expect(await value(page, "len(path1.nodes)")).toHaveText("2");
});

test("Enter finishes an open path", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await page.keyboard.press("p");
  await slideClick(page, 400, 300);
  await slideClick(page, 800, 500);
  await page.keyboard.press("Enter");
  await expect(log(page)).toContainText("Path([(0, 0), (400, 200)], x=400, y=300)");
  await expect(await value(page, "path1.closed")).toHaveText("False");
});

test("Arrow to token tags the selection and points at it, as one undo step", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, 'Code("value = 42", "python", x=600, y=400, size=48)');
  // Open the code editor and select "42".
  const box = (await page.getByTestId("slide").boundingBox())!;
  const scale = box.width / 1920;
  await page.mouse.dblclick(box.x + 620 * scale, box.y + 420 * scale);
  const editorText = page.getByTestId("markup-editor").locator(".cm-content");
  await editorText.click();
  await page.keyboard.press("End");
  await page.keyboard.press("Shift+ArrowLeft");
  await page.keyboard.press("Shift+ArrowLeft");
  await page.getByTestId("arrow-to-token").click();
  await expect(log(page)).toContainText('code1.arrow_to("tag1")');
  await expect(await value(page, "code1.source")).toHaveText("value = «tag1:42»");
  await run(page, "undo()");
  await expect(await value(page, "code1.source")).toHaveText("value = 42");
  await expect(await value(page, "len(scene.elements)")).toHaveText("1");
});

// Known bug: this test fails until the bug is fixed.
test("an attached arrow end can be unbound from its row's menu", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, "box = Rect(x=800, y=100, w=200, h=100)\na = Arrow((100, 300), (400, 700))\na.end = box.ref.left_center\na.select()");
  await expect(panelRow(page, "end")).toBeVisible();
  const label = panelRow(page, "end").getByTestId("label-end");
  await expect(label, "the end row's label opens a menu").toBeVisible();
  await label.click();
  // The item may be in the menu itself or in the submenu of one of the row's parts.
  const unbind = page.getByTestId("menu-unbind-end").first();
  const part = page.getByTestId("menu-part-end").first();
  await expect(unbind.or(part).first()).toBeVisible();
  if (!(await unbind.isVisible())) await part.hover();
  await unbind.click();
  await expect(await value(page, "a.definition('end')")).toContainText("Const");
});
