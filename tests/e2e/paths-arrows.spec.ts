import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { drag, launch, open, tempProject } from "./support/editor";

const prompt = (page: Page) => page.getByTestId("console-prompt").locator(".cm-content");
const log = (page: Page) => page.getByTestId("console-log");

async function run(page: Page, command: string) {
  await prompt(page).click();
  await page.keyboard.insertText(command);
  await page.keyboard.press("Shift+Enter");
  await expect(prompt(page)).not.toContainText(command.split("\n")[0]);
}

async function value(page: Page, expression: string) {
  await run(page, `print(${expression})`);
  return log(page).locator('[data-kind="output"]').last();
}

/** The end handle's centre in slide units. */
async function endHandle(page: Page) {
  const handle = page.locator('[data-handle="end"]');
  await expect(handle).toHaveCount(1);
  return {
    x: Number(await handle.getAttribute("cx")),
    y: Number(await handle.getAttribute("cy")),
  };
}

test("an arrow drawn with Ctrl onto an anchor follows its target", async ({ page }) => {
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, "box = Rect(x=1000, y=400, w=200, h=100)");
  await page.getByTitle("Arrow (A)").click();
  await page.keyboard.down("Control");
  await drag(page, [300, 450], [996, 451]);
  await page.keyboard.up("Control");
  await expect(log(page)).toContainText("Arrow((300, 450), rect1.left)");
  await expect(page.locator('[data-relation-label="end"]')).toHaveText("→ rect1.left");
  expect(await endHandle(page)).toEqual({ x: 1000, y: 450 });

  await run(page, "box.move(0, 100)");
  await expect.poll(async () => (await endHandle(page)).y).toBe(550);
  await expect(await value(page, "path1.end.y")).toHaveText("550");
});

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
