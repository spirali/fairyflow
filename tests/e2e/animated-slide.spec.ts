import { copyFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./support/test";
import { launch, open, repoRoot, tempProject } from "./support/editor";
import { focusCanvas, log, run, thumb, value } from "./support/timeline";

const code = Array.from({ length: 8 }, (_, i) => `let value${i} = ${i};`).join("\\n");

const SLIDE = `title = Text("Animated", x=100, y=40, name="title")
bullets = Column(*[Text(f"Bullet {i}") for i in range(1, 6)], gap=8, x=100, y=140, align="start", name="bullets")
listing = Code("${code}", language="rust", x=800, y=200, size=26, name="listing")
picture = Image("assets/gradient.png", x=100, y=720, w=256, name="picture")
box = Rect(x=800, y=200, w=500, h=40, fill="#ee993355", name="box")
bullets.children.stagger_births(cues=True, order="top")
playhead.go(5)
cue("fade")
picture.born_here(fade=0.4)
playhead.time = 0.4
cue("slide")
box.key(y=200, at=0, ease="linear")
box.key(y=400, at=1, ease="ease-in-out")`;

test("a whole animated slide from one cell plays, undoes, saves and reloads", async ({ page }) => {
  test.setTimeout(60_000);
  const root = tempProject();
  mkdirSync(join(root, "assets"), { recursive: true });
  copyFileSync(
    join(repoRoot, "tests/fixtures/content/gradient.png"),
    join(root, "assets/gradient.png"),
  );
  let editor = await launch(root);
  await open(page, editor);
  await run(page, SLIDE);
  await expect(log(page)).not.toContainText("Traceback");
  await expect(thumb(page, 6)).toBeVisible();
  await expect(await value(page, "box.keys('y')[1][2]")).toHaveText("400");

  // Plays the last step.
  await focusCanvas(page);
  await page.keyboard.press("Home");
  await page.keyboard.press("Space");
  await expect(page.getByTestId("timeline-readout")).toHaveText("f 030 / 030", { timeout: 3000 });

  // Saves and reloads.
  await page.waitForTimeout(500);
  await editor.stop();
  editor = await launch(root);
  await open(page, editor);
  await expect(thumb(page, 6)).toBeVisible();
  await expect(await value(page, "box.keys('y')[1][2]")).toHaveText("400");
  await expect(await value(page, "bullets.children[2].born")).toHaveText("3");

  // One undo removes the whole cell's work.
  await run(page, "undo()");
  await expect(page.getByTestId("segment-counter")).toContainText("/ 7");
  await editor.stop();
});
