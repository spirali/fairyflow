import { expect } from "@playwright/test";
import { test } from "./support/test";
import { open } from "./support/editor";
import { launch } from "./support/launch";
import { run, value } from "./support/panel";

// Feature 015, US5: the editor says when it cannot work (FR-025 to FR-029, SC-006).

test("a link without its key shows the missing-key page", async ({ page }) => {
  const editor = await launch();
  try {
    await page.goto(editor.url.replace(/#secret=[0-9a-f]+/, ""));
    await expect(page.getByTestId("editor-no-key")).toBeVisible();
    await expect(page.getByTestId("editor-no-key")).toContainText("printed when the editor started");
  } finally {
    await editor.stop();
  }
});

test("a wrong key shows the refused-key page", async ({ page }) => {
  const editor = await launch();
  try {
    await page.goto(editor.url.replace(/#secret=[0-9a-f]+/, "#secret=deadbeef"));
    await expect(page.getByTestId("editor-key-refused")).toBeVisible();
  } finally {
    await editor.stop();
  }
});

test("a stopped server shows the overlay at once and blocks input", async ({ page }) => {
  const editor = await launch();
  const sent: string[] = [];
  page.on("websocket", (socket) => socket.on("framesent", (frame) => sent.push(String(frame.payload))));
  await open(page, editor);
  await run(page, "r = Rect(x=100, y=100)");
  expect(sent.length).toBeGreaterThan(0);
  await editor.stop();
  const overlay = page.getByTestId("connection-lost");
  await expect(overlay).toBeVisible();
  await expect(overlay).toContainText("Changes made now would not be saved");

  const before = sent.length;
  await page.keyboard.press("Delete");
  await page.keyboard.press("Control+z");
  await page.keyboard.press("ArrowLeft");
  await page.mouse.click(600, 400);
  expect(sent.length).toBe(before);

  await overlay.getByRole("button", { name: "Reconnect" }).click();
  await expect(page.getByTestId("connection-lost-reason")).toHaveText("The editor is still unreachable.");
});

test("a server that stops answering is noticed, and reconnecting restores the editor", async ({ page }) => {
  await page.addInitScript(() => {
    window.__fairyflowHeartbeat = { intervalMs: 200, timeoutMs: 800 };
  });
  const editor = await launch();
  try {
    await open(page, editor);
    await run(page, "r = Rect(x=100, y=100)");
    editor.pause();
    await expect(page.getByTestId("connection-lost")).toBeVisible({ timeout: 5_000 });
    editor.resume();
    await page.getByTestId("connection-lost").getByRole("button", { name: "Reconnect" }).click();
    await expect(page.getByTestId("connection-lost")).toHaveCount(0);
    await expect(await value(page, "r.x")).toHaveText("100");
  } finally {
    editor.resume();
    await editor.stop();
  }
});

test("a window resized while the connection is lost is drawn at its new size", async ({ page }) => {
  await page.addInitScript(() => {
    window.__fairyflowHeartbeat = { intervalMs: 200, timeoutMs: 800 };
  });
  const editor = await launch();
  // The canvas the server drew, and the one the window's size asks for, in device pixels.
  const widths = () =>
    page.evaluate(() => {
      const canvas = document.querySelector<HTMLCanvasElement>("[data-testid=slide-canvas]")!;
      return {
        drawn: canvas.width,
        wanted: Math.round(canvas.getBoundingClientRect().width * window.devicePixelRatio),
      };
    });
  const drawnAtItsSize = () => expect.poll(async () => {
    const { drawn, wanted } = await widths();
    return Math.abs(drawn - wanted) <= 1;
  }).toBe(true);
  try {
    await open(page, editor);
    await drawnAtItsSize();
    const before = (await widths()).wanted;
    editor.pause();
    await expect(page.getByTestId("connection-lost")).toBeVisible({ timeout: 5_000 });
    await page.setViewportSize({ width: 1280, height: 720 });
    await expect.poll(async () => (await widths()).wanted).toBeLessThan(before);
    editor.resume();
    await page.getByTestId("connection-lost").getByRole("button", { name: "Reconnect" }).click();
    await expect(page.getByTestId("connection-lost")).toHaveCount(0);
    await drawnAtItsSize();
  } finally {
    editor.resume();
    await editor.stop();
  }
});
