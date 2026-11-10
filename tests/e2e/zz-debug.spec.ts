import { type Page, expect, test } from "@playwright/test";
import { BACKGROUND, FILL, drag, expectPixel, launch, open, sceneNames, sceneRow } from "./support/editor";

async function focusScenes(page: Page, name: string) {
  await sceneRow(page, name).click();
  await expect(sceneRow(page, name)).toHaveAttribute("data-current", "true");
}

test("trace", async ({ page }) => {
  const editor = await launch();
  await open(page, editor);
  const log: string[] = [];
  page.on("websocket", (ws) => {
    ws.on("framesent", (f) => {
      if (typeof f.payload === "string" && !f.payload.includes("frame_ack")) log.push(`> ${f.payload.slice(0, 90)}`);
    });
    ws.on("framereceived", (f) => {
      if (typeof f.payload === "string" && /"(refused|console_line)"/.test(f.payload)) log.push(`< ${f.payload.slice(0, 140)}`);
    });
  });
  await page.reload();
  await open(page, editor);
  await page.keyboard.press("r");
  await drag(page, [100, 100], [300, 300]);
  await page.keyboard.press("Control+n");
  const field = page.getByLabel("Name");
  await field.fill("other");
  await field.press("Enter");
  await expect(sceneRow(page, "other")).toBeVisible();
  await focusScenes(page, "scene-1");
  await expectPixel(page, 200, 200, FILL);
  await focusScenes(page, "other");
  await expectPixel(page, 200, 200, BACKGROUND);
  log.push(`names before undo: ${await sceneNames(page)}`);
  await page.keyboard.press("Control+z");
  await page.waitForTimeout(500);
  log.push(`after undo 1: ${await sceneNames(page)}`);
  console.log(log.join("\n"));
  await editor.stop();
});
