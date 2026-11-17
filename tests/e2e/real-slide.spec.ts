import { copyFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { click, drag, elementRow, launch, open, repoRoot, tempProject } from "./support/editor";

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

function projectWithImage(): string {
  const root = tempProject();
  mkdirSync(join(root, "assets"), { recursive: true });
  copyFileSync(
    join(repoRoot, "tests/fixtures/content/gradient.png"),
    join(root, "assets/gradient.png"),
  );
  return root;
}

const code = Array.from({ length: 20 }, (_, i) => `let value${i} = ${i};`).join("\\n");

const SLIDE = `title = Text("A real slide", x=100, y=40, name="title")
bullets = Column(*[Text(f"Bullet {i}") for i in range(1, 6)], gap=8, x=100, y=140, align="start", name="bullets")
listing = Code("fn «entry:main»() {\\n${code}\\n}", language="rust", x=700, y=40, size=26, name="listing")
picture = Image("assets/gradient.png", x=100, y=700, w=256, name="picture")
pin = Ellipse(w=30, h=30, fill="#ee9933", name="pin")
pin.left = listing.tag("entry").right + (12, 0)`;

test("a whole slide is built from the console and every kind works like a rectangle", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const root = projectWithImage();
  let editor = await launch(root);
  await open(page, editor);
  await run(page, SLIDE);
  await expect(log(page)).not.toContainText("Traceback");
  for (const id of ["text1", "column1", "code1", "img1", "ellipse1"]) {
    await expect(elementRow(page, id)).toBeVisible();
  }
  await expect(elementRow(page, "text6")).toBeVisible();
  await expect(page.locator('[data-element-row="text6"]')).toHaveAttribute("data-kind", "text");

  // The pinned element follows its token.
  const pinX = await (await value(page, "pin.x")).textContent();
  expect(Number(pinX)).toBeGreaterThan(700);

  // Every kind selects from the canvas, drags, and undoes in one step.
  await run(page, 'shape_line = Line(x=1300, y=800, x2=1700, y2=800, stroke="white", stroke_width=6)');
  await run(page, 'shape_box = Rect(x=1300, y=850, w=200, h=100, name="shape_box")');
  const cases: [string, string, [number, number], string][] = [
    ["text1", "title", [130, 70], "100"],
    ["img1", "picture", [200, 760], "100"],
    ["path1", "shape_line", [1500, 800], "1300"],
    ["rect1", "shape_box", [1400, 900], "1300"],
  ];
  for (const [id, name, at, before] of cases) {
    await click(page, at[0], at[1]);
    await expect(elementRow(page, id)).toHaveAttribute("data-selected", "true");
    await drag(page, at, [at[0] + 40, at[1] + 20]);
    await expect(await value(page, `${name}.x`)).toHaveText(String(Number(before) + 40));
    await run(page, "undo()");
    await expect(await value(page, `${name}.x`)).toHaveText(before);
  }

  // Everything survives a save and a reload.
  await page.waitForTimeout(500);
  await editor.stop();
  editor = await launch(root);
  await open(page, editor);
  for (const id of ["text1", "column1", "code1", "img1", "ellipse1", "path1", "rect1"]) {
    await expect(elementRow(page, id)).toBeVisible();
  }
  const after = await (await value(page, "pin.x")).textContent();
  expect(after).toBe(pinX);
  await run(page, "listing.move(50, 0)");
  await expect(await value(page, "pin.x")).toHaveText(String(Number(pinX) + 50));
  await editor.stop();
});
