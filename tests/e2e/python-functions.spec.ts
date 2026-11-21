import { expect } from "@playwright/test";
import { test } from "./support/test";
import { launch, open, tempProject } from "./support/editor";
import { focusCanvas, log, run } from "./support/timeline";

// Feature 021: a scene whose bindings call Python functions is baked when Play is pressed.

// A slow function, so that "Preparing…" is on screen long enough to see: 31 moments of 40 ms.
const WAVE = `import time
@ff2.function
def wave(t):
    time.sleep(0.04)
    return 300 + 10 * t`;

const SLIDE = `dot = Rect(x=100, y=100, w=40, h=40, name="dot")
clock = Rect(x=0, y=600, w=40, h=40, name="clock")
clock.key(x=0, at=0, ease="linear")
clock.key(x=100, at=1, ease="linear")
dot.y = expr("wave(clock.x)")`;

const play = (page: import("@playwright/test").Page) => page.getByRole("button", { name: /^(Play|Stop|Preparing…)$/ });
const readout = (page: import("@playwright/test").Page) => page.getByTestId("timeline-readout");

test("Play shows Preparing… and then plays; a failing function refuses to play", async ({ page }) => {
  test.setTimeout(60_000);
  const editor = await launch(tempProject());
  await open(page, editor);
  await run(page, WAVE);
  await run(page, SLIDE);
  await expect(log(page)).not.toContainText("Traceback");

  await focusCanvas(page);
  await page.keyboard.press("Home");
  await expect(readout(page)).toHaveText("f 000 / 030");
  await play(page).click();
  await expect(page.getByRole("button", { name: "Preparing…" })).toBeVisible();
  await expect(readout(page)).toHaveText("f 030 / 030", { timeout: 15_000 });
  await expect(page.getByRole("button", { name: "Preparing…" })).toHaveCount(0);

  // The function now fails. Registering it again makes the bake out of date, so Play prepares
  // again, finds the failure and does not play.
  await run(
    page,
    `@ff2.function
def wave(t):
    raise ValueError("boom")`,
  );
  await focusCanvas(page);
  await page.keyboard.press("Home");
  await expect(readout(page)).toHaveText("f 000 / 030");
  await play(page).click();
  await expect(log(page)).toContainText("boom", { timeout: 15_000 });
  await expect(log(page)).toContainText("dot.y");
  await expect(play(page)).toHaveAccessibleName("Play");
  await expect(readout(page)).toHaveText("f 000 / 030");
  await editor.stop();
});
