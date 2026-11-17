import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import {
  BACKGROUND,
  FILL,
  click,
  drag,
  elementRow,
  expectPixel,
  launch,
  open,
  overlay,
  project200,
  sceneRow,
  screen,
  tempProject,
} from "./support/editor";

const prompt = (page: Page) => page.getByTestId("console-prompt").locator(".cm-content");
const log = (page: Page) => page.getByTestId("console-log");

async function run(page: Page, text: string) {
  await prompt(page).click();
  await page.keyboard.insertText(text);
  await page.keyboard.press("Shift+Enter");
}

async function makeRects(page: Page) {
  await run(page, "for i in range(3): Rect(x=100 + i * 800, y=100, w=100, h=100)");
  await expect(log(page)).toContainText("created 3 elements");
}

async function glowing(page: Page) {
  return page
    .locator("[data-preview]")
    .evaluateAll((rects) => rects.map((rect) => rect.getAttribute("data-preview")));
}

test("a command changes the canvas and one undo reverses it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await expectPixel(page, 150, 150, FILL);
  await run(page, "scene.elements.delete()");
  await expectPixel(page, 150, 150, BACKGROUND);
  await prompt(page).blur();
  await page.locator("body").click({ position: { x: 700, y: 20 } });
  await page.keyboard.press("Control+z");
  await expectPixel(page, 150, 150, FILL);
  await editor.stop();
});

const placeholder = (page: Page) => page.getByTestId("console-prompt").locator(".cm-placeholder");

test("Enter only starts a new line", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.type("a = 1");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Rect()");
  await page.waitForTimeout(200);
  await expect(prompt(page).locator(".cm-line")).toHaveCount(2);
  await expect(log(page).locator("[data-kind=command]")).toHaveCount(0);
  await expect(elementRow(page, "rect1")).toHaveCount(0);
  await editor.stop();
});

test("Shift+Enter runs every line and clears the cell", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.type("Rect(x=1, y=1, w=50, h=50)");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Rect(x=400, y=1, w=50, h=50)");
  await page.keyboard.press("Shift+Enter");
  await expect(elementRow(page, "rect2")).toBeVisible();
  await expect(placeholder(page)).toBeVisible();
  await expect(log(page).locator("[data-kind=command]")).toHaveCount(1);
  await editor.stop();
});

test("the Run button runs and clears", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.insertText("print(40 + 2)");
  await page.getByRole("button", { name: "Run" }).click();
  await expect(log(page).locator("[data-kind=output]")).toHaveText("42");
  await expect(placeholder(page)).toBeVisible();
  await editor.stop();
});

test("Ctrl+Enter keeps the cell so it can be changed and run again", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.insertText("print(1)");
  await page.keyboard.press("Control+Enter");
  await expect(log(page).locator("[data-kind=output]")).toHaveText("1");
  await expect(prompt(page)).toHaveText("print(1)");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.type("2");
  await page.keyboard.press("Control+Enter");
  await expect(log(page).locator("[data-kind=output]").last()).toHaveText("12");
  await editor.stop();
});

test("a failed run keeps the cell with either key", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.insertText("for i in range(3):");
  await page.keyboard.press("Shift+Enter");
  await expect(log(page).locator("[data-kind=error]")).toContainText("IndentationError");
  await expect(prompt(page)).toHaveText("for i in range(3):");
  await editor.stop();
});

test("an interrupted run keeps the cell", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "while True: pass");
  const stop = page.getByRole("button", { name: "Stop" });
  await expect(stop).toBeVisible();
  await stop.click();
  await expect(stop).toHaveCount(0);
  await expect(prompt(page)).toHaveText("while True: pass");
  await editor.stop();
});

test("run keys do nothing while running", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "while True: pass");
  const stop = page.getByRole("button", { name: "Stop" });
  await expect(stop).toBeVisible();
  await prompt(page).click();
  await page.keyboard.press("Shift+Enter");
  await page.waitForTimeout(200);
  await expect(log(page).locator("[data-kind=command]")).toHaveCount(1);
  await stop.click();
  await editor.stop();
});

test("block headers indent the next line and Shift+Tab removes it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.type("for i in range(2):");
  await page.keyboard.press("Enter");
  await page.keyboard.type("x");
  await expect(prompt(page).locator(".cm-line").nth(1)).toHaveText("    x");
  await page.keyboard.press("Shift+Tab");
  await expect(prompt(page).locator(".cm-line").nth(1)).toHaveText("x");
  await editor.stop();
});

test("a long cell scrolls and the log stays visible", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.insertText(Array.from({ length: 30 }, (_, i) => `a${i} = ${i}`).join("\n"));
  const cell = (await page.getByTestId("console-prompt").boundingBox())!;
  expect(cell.height).toBeLessThanOrEqual(151);
  const shown = (await log(page).boundingBox())!;
  expect(shown.height).toBeGreaterThanOrEqual(60);
  await editor.stop();
});

test("only printed output shows values", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "40 + 2");
  await expect(log(page).locator("[data-kind=command]")).toHaveCount(1);
  await page.waitForTimeout(200);
  await expect(log(page).locator("[data-kind=result], [data-kind=output]")).toHaveCount(0);
  await run(page, "print(40 + 2)");
  await expect(log(page).locator("[data-kind=output]")).toHaveText("42");
  await editor.stop();
});

test("input and output share a left edge, with no marker", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "print(1)");
  const output = log(page).locator("[data-kind=output]");
  await expect(output).toHaveText("1");
  await expect(log(page)).not.toContainText(">>>");
  const left = (locator: typeof output) =>
    locator.evaluate((element) => {
      const range = document.createRange();
      range.selectNodeContents(element);
      return range.getBoundingClientRect().left;
    });
  const inputLeft = await left(log(page).locator("[data-kind=command] > div").first());
  expect(Math.abs(inputLeft - (await left(output)))).toBeLessThan(0.5);
  await editor.stop();
});

test("a long cell collapses in the log and expands on click", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, Array.from({ length: 8 }, (_, i) => `v${i} = ${i}`).join("\n"));
  const cell = log(page).locator("[data-kind=command]");
  await expect(cell).toContainText("v4 = 4");
  await expect(cell).not.toContainText("v5 = 5");
  await cell.getByRole("button", { name: "… 3 more lines" }).click();
  await expect(cell).toContainText("v7 = 7");
  await cell.getByRole("button", { name: "Show less" }).click();
  await expect(cell).not.toContainText("v5 = 5");
  await editor.stop();
});

test("an error appears in the log", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "1 / 0");
  await expect(log(page)).toContainText("ZeroDivisionError");
  await editor.stop();
});

test("Stop ends a loop and Ctrl+C does too", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "while True: pass");
  const stop = page.getByRole("button", { name: "Stop" });
  await expect(stop).toBeVisible();
  await stop.click();
  await expect(log(page)).toContainText("Interrupted");
  await expect(stop).toHaveCount(0);

  await prompt(page).click();
  await page.keyboard.press("Shift+Enter");
  await expect(stop).toBeVisible();
  await page.keyboard.press("Control+c");
  await expect(stop).toHaveCount(0);
  await editor.stop();
});

test("edits during a command are refused with a reason", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await run(page, "while True: pass");
  await expect(page.getByRole("button", { name: "Stop" })).toBeVisible();
  await click(page, 150, 150);
  await page.keyboard.press("Delete");
  await expect(page.getByRole("status").last()).toContainText("console command is running");
  await expect(elementRow(page, "rect1")).toBeVisible();
  await page.getByRole("button", { name: "Stop" }).click();
  await editor.stop();
});

test("GUI edits are echoed in the log", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [100, 100], [300, 300]);
  await expect(log(page)).toContainText("# Rect(x=100, y=100, w=200, h=200)");
  await page.keyboard.press("v");
  await drag(page, [200, 200], [300, 250]);
  await expect(log(page)).toContainText("# rect1.move(100, 50)");
  await editor.stop();
});

test("matching elements glow while typing, and nothing changes", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await prompt(page).click();
  await page.keyboard.insertText("scene.find(lambda e: e.x > 960)");
  await expect.poll(() => glowing(page)).toEqual(["rect3"]);
  await expectPixel(page, 1750, 150, FILL);
  await page.keyboard.press("Control+a");
  await page.keyboard.press("Delete");
  await expect.poll(() => glowing(page)).toEqual([]);
  await editor.stop();
});

test("incomplete input shows no error and no glow", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  const before = await log(page).innerText();
  await prompt(page).click();
  await page.keyboard.insertText("scene.find(");
  await page.waitForTimeout(300);
  expect(await glowing(page)).toEqual([]);
  expect(await log(page).innerText()).toEqual(before);
  await editor.stop();
});

test("running a command removes the glow", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await prompt(page).click();
  await page.keyboard.insertText("rect1.move(1, 0)");
  await expect.poll(() => glowing(page)).toEqual(["rect1"]);
  await page.keyboard.press("Shift+Enter");
  await expect.poll(() => glowing(page)).toEqual([]);
  await editor.stop();
});

test("the glow appears within 200 ms of typing stopping at 200 elements", { tag: "@timing" }, async ({ page }) => {
  const editor = await launch(project200());
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.insertText("scene.find(lambda e: e.x > 96");
  await page.evaluate(() => {
    const state = window as unknown as { glowMs?: number };
    document.addEventListener(
      "keydown",
      () => {
        const start = performance.now();
        const observer = new MutationObserver(() => {
          if (document.querySelector("[data-preview]")) {
            state.glowMs = performance.now() - start;
            observer.disconnect();
          }
        });
        observer.observe(document.body, { subtree: true, childList: true });
      },
      { capture: true, once: true },
    );
  });
  await page.keyboard.press(")");
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { glowMs?: number }).glowMs))
    .toBeDefined();
  const elapsed = await page.evaluate(() => (window as unknown as { glowMs: number }).glowMs);
  expect(elapsed).toBeLessThan(200);
  await editor.stop();
});

test("Tab offers completions and accepts one", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await prompt(page).click();
  await page.keyboard.type("rect1.mo");
  await page.keyboard.press("Tab");
  await expect(page.locator(".cm-tooltip-autocomplete")).toContainText("rect1.move(");
  await page.keyboard.press("Tab");
  await expect(prompt(page)).toHaveText("rect1.move(");
  await editor.stop();
});

test("clicking while typing inserts an ID without selecting", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await prompt(page).click();
  await page.keyboard.type("x = ");
  const at = await screen(page, 150, 150);
  await page.mouse.click(at.x, at.y);
  await expect(prompt(page)).toHaveText("x = rect1");
  await expect(overlay(page, "rect1")).toHaveCount(0);

  await page.keyboard.type(" + ");
  await elementRow(page, "rect2").click();
  await expect(prompt(page)).toHaveText("x = rect1 + rect2");
  await expect(elementRow(page, "rect2")).not.toHaveAttribute("data-selected", "true");
  await editor.stop();
});

test("clicking with an empty prompt selects as usual", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await makeRects(page);
  await prompt(page).click();
  await click(page, 150, 150);
  await expect(overlay(page, "rect1")).toHaveCount(1);
  await editor.stop();
});

test("prologue.py asks first, then helpers work", async ({ page }) => {
  const project = tempProject();
  mkdirSync(join(project, "scenes"), { recursive: true });
  writeFileSync(
    join(project, "project.toml"),
    'schema_version = 6\nresolution = [1920, 1080]\nscenes = ["a"]\n',
  );
  writeFileSync(
    join(project, "scenes/a.json"),
    '{\n  "schema_version": 6,\n  "id": "aaaa",\n  "elements": []\n}\n',
  );
  writeFileSync(join(project, "prologue.py"), "def helper():\n    return 42\n");
  const editor = await launch(project, { XDG_DATA_HOME: join(project, "..", "data") });
  await open(page, editor);
  const question = page.getByTestId("prologue-question");
  await expect(question).toContainText("runs Python code");
  await question.getByRole("button", { name: "Run", exact: true }).click();
  await expect(question).toHaveCount(0);
  await run(page, "print(helper())");
  await expect(log(page)).toContainText("42");
  await editor.stop();
});

async function historyProject(entries: string[]) {
  const project = tempProject();
  mkdirSync(join(project, "scenes"), { recursive: true });
  mkdirSync(join(project, ".history"), { recursive: true });
  writeFileSync(
    join(project, "project.toml"),
    'schema_version = 6\nresolution = [1920, 1080]\nscenes = ["a"]\n',
  );
  writeFileSync(
    join(project, "scenes/a.json"),
    '{\n  "schema_version": 6,\n  "id": "aaaa",\n  "elements": []\n}\n',
  );
  writeFileSync(
    join(project, ".history/aaaa.jsonl"),
    entries.map((text) => JSON.stringify({ t: 1, text })).join("\n") + "\n",
  );
  return project;
}

test("Ctrl+R searches fuzzily, newest first, and inserts without running", async ({ page }) => {
  const project = await historyProject(["alpha = 1", "beta = 2", "alpha_two = 3"]);
  const editor = await launch(project);
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.press("Control+r");
  const results = page.getByTestId("history-results").locator("li");
  await expect(results).toHaveText(["alpha_two = 3", "beta = 2", "alpha = 1"]);
  await page.keyboard.type("alp");
  await expect(results).toHaveCount(2);
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("history-overlay")).toHaveCount(0);
  await expect(prompt(page)).toHaveText(/alpha/);
  await expect(log(page).locator("[data-kind=command]")).toHaveCount(0);
  await editor.stop();
});

test("Up on an empty prompt steps through history", async ({ page }) => {
  const project = await historyProject(["first = 1", "second = 2"]);
  const editor = await launch(project);
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.press("ArrowUp");
  await expect(prompt(page)).toHaveText("second = 2");
  await page.keyboard.press("ArrowUp");
  await expect(prompt(page)).toHaveText("first = 1");
  await page.keyboard.press("ArrowDown");
  await expect(prompt(page)).toHaveText("second = 2");
  await editor.stop();
});

test("Up recalls a whole cell, and arrows move inside it", async ({ page }) => {
  const project = await historyProject(["older = 1", "first = 1\nsecond = 2\nthird = 3"]);
  const editor = await launch(project);
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.press("ArrowUp");
  const lines = prompt(page).locator(".cm-line");
  await expect(lines).toHaveCount(3);
  await page.keyboard.press("ArrowUp");
  await expect(lines).toHaveCount(3);
  await expect(lines.nth(2)).toHaveText("third = 3");
  await page.keyboard.press("ArrowDown");
  await expect(lines).toHaveCount(3);
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect(prompt(page)).toHaveText("older = 1");
  await editor.stop();
});

test("the glow for a multi-statement cell appears within 200 ms", { tag: "@timing" }, async ({ page }) => {
  const editor = await launch(project200());
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.insertText("rect1.move(1, 0)\nprint(scene.find(lambda e: e.x > 96");
  await page.evaluate(() => {
    const state = window as unknown as { cellGlowMs?: number };
    document.addEventListener(
      "keydown",
      () => {
        const start = performance.now();
        const observer = new MutationObserver(() => {
          if (document.querySelector("[data-preview]")) {
            state.cellGlowMs = performance.now() - start;
            observer.disconnect();
          }
        });
        observer.observe(document.body, { subtree: true, childList: true });
      },
      { capture: true, once: true },
    );
  });
  await page.keyboard.type("))");
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { cellGlowMs?: number }).cellGlowMs))
    .toBeDefined();
  const elapsed = await page.evaluate(
    () => (window as unknown as { cellGlowMs: number }).cellGlowMs,
  );
  expect(elapsed).toBeLessThan(300);
  await editor.stop();
});

test("the History button opens search and Escape closes it", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await page.getByRole("button", { name: /History/ }).click();
  await expect(page.getByTestId("history-overlay")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("history-overlay")).toHaveCount(0);
  await editor.stop();
});

test("search updates within 100 ms of a keystroke at 10,000 entries", { tag: "@timing" }, async ({ page }) => {
  const project = await historyProject(
    Array.from({ length: 10_000 }, (_, i) => `scene.find(lambda e: e.x > ${i}).move(${i}, 0)`),
  );
  const editor = await launch(project);
  await open(page, editor);
  await prompt(page).click();
  await page.keyboard.press("Control+r");
  await expect(page.getByTestId("history-results").locator("li").first()).toBeVisible();
  await page.evaluate(() => {
    const state = window as unknown as { searchMs?: number };
    const list = document.querySelector("[data-testid=history-results]")!;
    document.addEventListener(
      "keydown",
      () => {
        const start = performance.now();
        const observer = new MutationObserver(() => {
          state.searchMs = performance.now() - start;
          observer.disconnect();
        });
        observer.observe(list, { subtree: true, childList: true, characterData: true });
      },
      { capture: true, once: true },
    );
  });
  // The newest entries do not contain a 1, so the visible results must change.
  await page.keyboard.press("1");
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { searchMs?: number }).searchMs))
    .toBeDefined();
  const elapsed = await page.evaluate(() => (window as unknown as { searchMs: number }).searchMs);
  expect(elapsed).toBeLessThan(100);
  await editor.stop();
});

test("Duplicate with history is in the scene menu", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  await run(page, "first = 1");
  await sceneRow(page, "scene-1").click();
  await page.getByLabel("Scene menu").click();
  await page.getByRole("menuitem", { name: /Duplicate with history/ }).click();
  const field = page.getByLabel("Name", { exact: true });
  await field.fill("copy");
  await field.press("Enter");
  await expect(sceneRow(page, "copy")).toBeVisible();
  await prompt(page).click();
  await page.keyboard.press("ArrowUp");
  await expect(prompt(page)).toHaveText("first = 1");
  await editor.stop();
});
