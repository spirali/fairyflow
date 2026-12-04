import { expect, type Page } from "@playwright/test";
import { test } from "./support/test";
import { panelRow, run, selectInTree, start, typeInRow, value } from "./support/panel";

// Feature 024, FR-010a: every kind with a size offers the same size actions, and keys its width
// and height from the canvas handles and from the Properties panel alike.

const STACK = `@ff.component
def stack(c):
    c.add(Rect(w=c.w, h=40, name="cell"), at=(0, 0))
`;

const MAKE: Record<string, string> = {
  rect: "e = Rect(x=100, y=100, w=200, h=100)",
  ellipse: "e = Ellipse(x=100, y=100, w=200, h=100)",
  image: 'e = Image("assets/gradient.png", x=100, y=100, w=200)',
  group: "e = Group(Rect(x=100, y=100, w=200, h=100), w=200, h=100)",
  component: "e = Component(stack, x=100, y=100, w=200, h=100)",
};
const KINDS = Object.keys(MAKE);

async function make(page: Page, kind: string): Promise<string> {
  if (kind === "component") await run(page, STACK);
  await run(page, MAKE[kind]);
  const id = ((await (await value(page, "e.id")).textContent()) ?? "").trim();
  await selectInTree(page, id);
  // A group's size rows are with its layout; a component opens on its parameters.
  if (kind === "group") await page.getByTestId("panel-tabs").locator('[data-tab="layout"]').click();
  if (kind === "component") await page.getByTestId("panel-tabs").locator('[data-tab="position"]').click();
  return id;
}

async function number(page: Page, expression: string): Promise<number> {
  return Number(await (await value(page, expression)).textContent());
}

/** Moves the playhead and waits until the editor has moved it. */
async function goTo(page: Page, seconds: number): Promise<void> {
  await run(page, `playhead.time = ${seconds}`);
  await expect.poll(() => number(page, "playhead.time")).toBeCloseTo(seconds, 2);
}

async function offersAutomatic(page: Page): Promise<boolean> {
  await panelRow(page, "w").getByTestId("label-w").click();
  const offered = await page.getByTestId("menu-make-automatic-w").count();
  await page.keyboard.press("Escape");
  return offered > 0;
}

for (const kind of KINDS) {
  const automatic = kind === "image" || kind === "group";

  test(`${kind}: "Make automatic" is ${automatic ? "" : "not "}offered on the width`, async ({ page }) => {
    const editor = await start(page);
    await make(page, kind);
    expect(await offersAutomatic(page)).toBe(automatic);
    await editor.stop();
  });

  test(`${kind}: width edits from the panel at two times are keys that animate`, async ({ page }) => {
    const editor = await start(page);
    await make(page, kind);
    await page.getByTestId("record").click();
    await goTo(page, 0);
    await typeInRow(page, "w", "100");
    await goTo(page, 0.4);
    await typeInRow(page, "w", "300");
    expect(await number(page, "len(e.keys('w'))")).toBeGreaterThanOrEqual(2);
    // Between the keys the width is between theirs.
    await goTo(page, 0.2);
    const [early, late] = [await number(page, "e.w"), 300];
    await goTo(page, 0);
    const before = await number(page, "e.w");
    expect(early).toBeGreaterThan(Math.min(before, late));
    expect(early).toBeLessThan(Math.max(before, late));
    await editor.stop();
  });

  test(`${kind}: dragging a resize handle in record mode keys the width`, async ({ page }) => {
    const editor = await start(page);
    await make(page, kind);
    await page.getByTestId("record").click();
    await goTo(page, 0);
    await run(page, "e.select()");
    const drag = async (dx: number) => {
      const handle = page.getByTestId("resize-handle-r");
      await expect(handle).toBeVisible();
      const box = (await handle.boundingBox())!;
      const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + dx / 2, y);
      await page.mouse.move(x + dx, y);
      await page.mouse.up();
    };
    await drag(30);
    await goTo(page, 0.4);
    await drag(30);
    await expect.poll(() => number(page, "len(e.keys('w'))")).toBeGreaterThanOrEqual(2);
    await editor.stop();
  });
}
