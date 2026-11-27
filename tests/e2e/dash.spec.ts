import { expect } from "@playwright/test";
import { test } from "./support/test";
import {
  echoCount,
  expectEcho,
  field,
  panelRow,
  rowError,
  run,
  selectInTree,
  showing,
  start,
  typeInRow,
  undo,
  value,
} from "./support/panel";

// Feature 027 (dashed strokes): the Properties panel.

test("a preset or typed lengths dash a line, one undo step each", async ({ page }) => {
  const editor = await start(page);
  await run(page, "line = Line(x=200, y=300, x2=800, y2=300, stroke_width=2)\nbare = Rect()");
  await selectInTree(page, "path1");
  await showing(page, panelRow(page, "dash"));
  const preset = field(page, "dash-preset");
  await expect(preset).toHaveValue("solid");

  await preset.selectOption("dashed");
  await expectEcho(page, "path1.dash = [8, 4]");
  await expect(field(page, "dash")).toHaveValue("8 4");
  await undo(page);
  await expect(preset).toHaveValue("solid");

  await preset.selectOption("dotted");
  await expectEcho(page, 'path1.dash = [0, 4]; path1.line_cap = "round"');
  await expect(field(page, "line_cap")).toHaveValue("round");
  await expect(preset).toHaveValue("dotted");

  await typeInRow(page, "dash", "12 6 2 6");
  await expectEcho(page, "path1.dash = [12, 6, 2, 6]");
  await expect(preset).toHaveValue("custom");

  const before = await echoCount(page);
  await typeInRow(page, "dash", "4 -2");
  await expect(rowError(page, "dash")).toContainText("dash");
  expect(await echoCount(page)).toBe(before);
  await expect(await value(page, "line.dash")).toHaveText("[12, 6, 2, 6]");

  // Without a stroke there is nothing to dash.
  await selectInTree(page, "rect1");
  await expect(panelRow(page, "fill")).toBeVisible();
  await expect(panelRow(page, "dash")).toHaveCount(0);
  await editor.stop();
});

test("a keyed offset shows its keyframe states in the panel", async ({ page }) => {
  const editor = await start(page);
  await run(
    page,
    [
      "line = Line(x=200, y=300, x2=800, y2=300, stroke_width=4, dash=[12, 6])",
      'line.key(dash_offset=0, at=0); line.key(dash_offset=36, at=2, ease="linear")',
      "playhead.time = 0",
    ].join("\n"),
  );
  await selectInTree(page, "path1");
  await showing(page, panelRow(page, "dash_offset"));
  await expect(panelRow(page, "dash_offset")).toHaveAttribute("data-source", "on_key");
  await run(page, "playhead.time = 1");
  await expect(panelRow(page, "dash_offset")).toHaveAttribute("data-source", "interpolated");
  await expect(field(page, "dash_offset")).toHaveValue("18");
  await editor.stop();
});
