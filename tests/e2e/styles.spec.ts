import { expect, type Locator, type Page } from "@playwright/test";
import { click, drag, expectPixel, screen } from "./support/editor";
import { test } from "./support/test";
import {
  expectEcho,
  field,
  run,
  selectInTree,
  showTab,
  start,
  undo,
  value,
} from "./support/panel";

// Feature 028 (element styles): the Style tab, the Styles window and the tool style chip.

const GREEN = [0, 255, 0];

const styles = (page: Page) => page.getByTestId("styles-window");
const styleField = (page: Page, member: string) => styles(page).getByTestId(`field-${member}`);

/** Types into a field and confirms with Enter. */
async function enter(input: Locator, text: string) {
  await input.click();
  await input.press("Control+a");
  await input.pressSequentially(text);
  await input.press("Enter");
}

const styleRow = (page: Page, name: string) => page.locator(`[data-style-row="${name}"]`);

/** Shows a style in the Styles window, opening the window with its button if need be. */
async function openStyle(page: Page, name: string) {
  if (!(await styles(page).isVisible())) await page.getByTestId("edit-styles").click();
  await styleRow(page, name).getByRole("button").first().click();
  await expect(page.getByTestId("style-details")).toHaveAttribute("data-style", name);
}

test("a look saved as a style is drawn again with the line tool", async ({ page }) => {
  await start(page);
  await run(page, "first = Line(x=200, y=200, x2=900, y2=200)");
  await selectInTree(page, "path1");
  await showTab(page, "style");
  await enter(field(page, "stroke_color"), "#00ff00");
  await expectEcho(page, 'path1.stroke_color = "#00ff00"');
  await enter(field(page, "stroke_width"), "20");
  await expectEcho(page, "path1.stroke_width = 20");
  await page.getByTestId("style-new").click();
  await page.getByTestId("style-name-input").fill("connector");
  await page.getByTestId("style-name-input").press("Enter");
  await expectEcho(page, 'project.styles.from_element(path1, "connector")');
  await expect(field(page, "style")).toHaveValue("connector");
  await expect(page.getByTestId("style-reset-all")).toBeDisabled();

  // The chip shows while a creation tool is active and nothing is selected.
  await click(page, 1800, 1000);
  await page.locator('[data-tool="line"]').click({ modifiers: ["Shift"] });
  const chip = page.getByTestId("tool-style-chip");
  await expect(chip).toHaveText("line");
  await chip.click();
  await page.getByTestId("tool-style-connector").click();
  await expect(chip).toHaveText("connector");
  for (const [i, y] of [400, 600, 800].entries()) {
    await drag(page, [200, y], [900, y]);
    await expectEcho(
      page,
      `Line(x=200, y=${y}, x2=900, y2=${y}, style="connector")`,
    );
    await expectPixel(page, 500, y + 7, GREEN);
    await expect(page.locator(`[data-element-row="path${i + 2}"]`)).toBeVisible();
  }
  // The rectangle tool has its own style.
  await page.keyboard.press("Escape");
  await click(page, 1800, 1000);
  await page.locator('[data-tool="rect"]').click();
  await expect(chip).toHaveText("shape");
  await page.locator('[data-tool="select"]').click();

  for (const id of ["path2", "path3", "path4"]) {
    await selectInTree(page, id);
    await showTab(page, "style");
    await expect(field(page, "style")).toHaveValue("connector");
    await expect(page.getByTestId("style-reset-all")).toBeDisabled();
  }
});

test("the Styles window restyles every user, and deleting a style changes no look", async ({
  page,
}) => {
  await start(page);
  await run(
    page,
    [
      'first = Line(x=200, y=300, x2=900, y2=300, stroke="#00ff00", stroke_width=4)',
      'project.styles.from_element(first, "connector")',
      'Line(x=200, y=500, x2=900, y2=500, style="connector")',
    ].join("\n"),
  );
  await openStyle(page, "connector");
  await expect(page.getByTestId("style-users")).toHaveText("Used by 2 elements in 1 scene");
  await enter(styleField(page, "stroke_width"), "40");
  await expectEcho(page, "project.styles.connector.stroke_width = 40");
  await expectPixel(page, 500, 315, GREEN);
  await expectPixel(page, 500, 515, GREEN);

  await run(page, 'project.styles.new("optional")');
  await openStyle(page, "optional");
  await styleField(page, "base").selectOption("connector");
  await expectEcho(page, 'project.styles.optional.base = "connector"');
  await expect(page.getByTestId("style-chain")).toHaveText("optional ← connector");
  await expect(
    styles(page).locator(`[data-member="stroke_width"]`),
  ).toHaveAttribute("data-source", "inherited");
  await run(page, 'Line(x=200, y=700, x2=900, y2=700, style="optional")');
  await expectPixel(page, 500, 715, GREEN);

  await page.getByTestId("style-menu-connector").click();
  await page.getByTestId("style-delete").click();
  await expectEcho(page, "del project.styles.connector");
  await expect(styleRow(page, "connector")).toHaveCount(0);
  await expect(page.getByTestId("style-chain")).toHaveText("optional");
  await expect(styles(page).locator(`[data-member="stroke_width"]`)).toHaveAttribute("data-source", "static");
  for (const y of [315, 515, 715]) await expectPixel(page, 500, y, GREEN);
  await undo(page);
  await expect(styleRow(page, "connector")).toBeVisible();

  await page.getByTestId("style-menu-connector").click();
  await page.getByTestId("style-rename").click();
  await page.getByLabel("Name").fill("link");
  await page.getByLabel("Name").press("Enter");
  await expectEcho(page, 'project.styles.connector.rename("link")');
  await expect(styleRow(page, "link")).toBeVisible();
  await expect(page.getByTestId("style-menu-shape")).toBeVisible();

  // The window leaves the editor usable; Escape or its button closes it.
  await expect(page.getByTestId("properties-panel")).toBeVisible();
  await styleRow(page, "link").getByRole("button").first().press("Escape");
  await expect(styles(page)).toHaveCount(0);
  await page.getByTestId("edit-styles").click();
  await page.getByTestId("edit-styles").click();
  await expect(styles(page)).toHaveCount(0);
});

test("the Style tab tells own values from inherited ones and resets them", async ({ page }) => {
  await start(page);
  await run(
    page,
    [
      'project.styles.new("hot", stroke_color="#ff0000", stroke_width=10)',
      'a = Line(x=200, y=300, x2=900, y2=300, style="hot", stroke_width=24)',
      "b = Line(x=200, y=500, x2=900, y2=500)",
    ].join("\n"),
  );
  await selectInTree(page, "path1");
  await showTab(page, "style");
  const panel = page.getByTestId("properties-panel");
  await expect(panel.locator('[data-part="stroke_width"]')).toHaveAttribute("data-source", "static");
  const color = panel.locator('[data-part="stroke_color"]');
  await expect(color).toHaveAttribute("data-source", "inherited");
  await expect(color).toHaveAttribute("title", "from hot");

  await page.getByTestId("label-stroke").click();
  await page.getByTestId("menu-part-stroke_width").hover();
  // The pointer travels into the submenu, as a hand does: a jump would close it.
  const reset = (await page.getByTestId("menu-reset-stroke_width").boundingBox())!;
  await page.mouse.move(reset.x + reset.width / 2, reset.y + reset.height / 2, { steps: 12 });
  await page.mouse.down();
  await page.mouse.up();
  await expectEcho(page, 'path1.inherit("stroke_width")');
  await expect(field(page, "stroke_width")).toHaveValue("10");

  await selectInTree(page, "path1", "path2");
  await showTab(page, "style");
  await expect(field(page, "style")).toHaveValue("");
  await field(page, "style").selectOption("hot");
  await expectEcho(page, 'scene.pick("path1", "path2").style = "hot"');
  await expect(field(page, "style")).toHaveValue("hot");
  await undo(page);
  await expect(field(page, "style")).toHaveValue("");
  await expect(await value(page, "(a.style, b.style)")).toHaveText("('hot', None)");
});

/** SC-002: one change of a style shows on the canvas and in every thumbnail within a second. */
test("a style change reaches 100 elements and the thumbnails within a second", {
  tag: "@timing",
}, async ({ page }) => {
  await start(page);
  const lines = (scene: string) =>
    `[${scene}Line(x=200, y=100 + i * 45, x2=900, y2=100 + i * 45, style="connector") for i in range(20)]`;
  await run(
    page,
    [
      'project.styles.new("connector", stroke_color="#00ff00", stroke_width=2)',
      `_ = ${lines("")}`,
      'others = [project.add_scene(f"extra{n}") for n in range(4)]',
      "_ = [other.Line(x=200, y=100 + i * 45, x2=900, y2=100 + i * 45, style='connector') for other in others for i in range(20)]",
      "cue(); cue(); cue(); cue()",
    ].join("\n"),
  );
  await expect(page.locator("[data-segment] img")).toHaveCount(5);
  await openStyle(page, "connector");
  await expect(page.getByTestId("style-users")).toHaveText("Used by 100 elements in 5 scenes");
  // Thumbnails of the new segments have settled once they show the thin lines alike.
  await expect
    .poll(() =>
      page.evaluate(
        () => new Set([...document.querySelectorAll<HTMLImageElement>("[data-segment] img")].map((i) => i.src)).size,
      ),
    )
    .toBe(1);
  const input = styleField(page, "stroke_width");
  await input.click();
  await input.fill("30");
  // A point the wide stroke covers and the thin one does not.
  const at = await screen(page, 500, 112);
  const elapsed = page.evaluate(
    ([x, y]) =>
      new Promise<number>((done) => {
        const images = () => [...document.querySelectorAll<HTMLImageElement>("[data-segment] img")];
        const before = images().map((image) => image.src);
        const canvas = document.querySelector<HTMLCanvasElement>("[data-testid=slide-canvas]")!;
        const green = () => {
          const box = canvas.getBoundingClientRect();
          const scale = canvas.width / box.width;
          const data = canvas
            .getContext("2d")!
            .getImageData(Math.round((x - box.x) * scale), Math.round((y - box.y) * scale), 1, 1).data;
          return data[1] > 200 && data[0] < 60;
        };
        let started = 0;
        document.addEventListener(
          "keydown",
          (event) => {
            if (event.key === "Enter") started = performance.now();
          },
          { capture: true, once: true },
        );
        const check = () => {
          const changed = images().every((image, i) => image.src !== before[i]);
          if (started && changed && green()) done(performance.now() - started);
          else requestAnimationFrame(check);
        };
        requestAnimationFrame(check);
      }),
    [at.x, at.y],
  );
  await input.press("Enter");
  expect(await elapsed).toBeLessThan(1000);
});
