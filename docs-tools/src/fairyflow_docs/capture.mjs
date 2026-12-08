// Captures the running editor for documentation screenshots (research R5).
//
// Usage: node capture.mjs <jobs.json>
// Each job is {url, typed, crop, steps, folder, scale}. `steps` are the GUI steps of the block
// (options.parse_steps): actions on the editor, marks drawn on top of it, and `shot`s, each of
// which saves a picture. Pictures are taken at twice `scale`, to be shown at half size, so they
// stay sharp on high-density screens. Prints one JSON result per job:
// {"ok": true, "shots": [{"file", "caption", "marks"}]} or {"ok": false, "error": "..."}.
// `marks` are the numbers and labels drawn on a picture.
// Uses the Playwright and chromium the editor's browser tests already install in web/node_modules.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../../..");
const require = createRequire(join(repo, "web/package.json"));
const { chromium } = require("playwright");

const VIEWPORT = { width: 1920, height: 1080 };
const STEP_TIMEOUT = 5000;
const MARK_PADDING = 4; // between an element and its outline
const CROP_PADDING = 28; // around the marks, when they decide the crop
const DENSITY = 2; // device pixels per CSS pixel of the pictures

function locate(page, target) {
  switch (target.by) {
    case "testid":
      return page.getByTestId(target.name);
    case "region":
      return page.locator(`[data-docs-region="${target.name}"]`);
    case "text":
      return page.getByText(target.name, { exact: true });
    case "label":
      return page.getByLabel(target.name, { exact: true });
    default:
      return page.getByRole(target.role, { name: target.name, exact: true });
  }
}

async function visible(page, target) {
  const found = locate(page, target);
  await found.waitFor({ state: "visible", timeout: STEP_TIMEOUT });
  return found;
}

/** Draws the marks over the page and returns the box around everything drawn. */
function drawMarks(marks) {
  const ACCENT = "#ff8a3d";
  const INK = "#1b1205";
  const GAP = 56; // from an outline to its label
  const layer = document.createElement("div");
  layer.dataset.docsMarks = "";
  Object.assign(layer.style, { position: "fixed", inset: "0", pointerEvents: "none", zIndex: "2147483647" });
  document.body.appendChild(layer);
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("width", String(innerWidth));
  svg.setAttribute("height", String(innerHeight));
  svg.style.position = "absolute";
  svg.style.inset = "0";
  svg.innerHTML =
    `<defs><marker id="docs-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5" markerHeight="5"` +
    ` orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="${ACCENT}"/></marker></defs>`;
  layer.appendChild(svg);

  const badge = (number) => {
    const b = document.createElement("span");
    b.textContent = String(number);
    Object.assign(b.style, {
      display: "inline-grid", placeItems: "center", width: "24px", height: "24px", borderRadius: "50%",
      background: INK, color: ACCENT, font: "700 14px system-ui, sans-serif", flex: "none",
    });
    return b;
  };
  const place = (el, styles) => {
    Object.assign(el.style, { position: "absolute", ...styles });
    layer.appendChild(el);
    return el;
  };

  const labels = { left: [], right: [] };
  for (const mark of marks) {
    const x = mark.box.x - MARK_PADDING_PX, y = mark.box.y - MARK_PADDING_PX;
    const w = mark.box.width + 2 * MARK_PADDING_PX, h = mark.box.height + 2 * MARK_PADDING_PX;
    place(document.createElement("div"), {
      left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px`, boxSizing: "border-box",
      border: `3px solid ${ACCENT}`, borderRadius: "6px", boxShadow: "0 0 0 2px rgba(0,0,0,0.45)",
    });
    const outline = { x, y, w, h };
    if (mark.label) {
      const pill = place(document.createElement("div"), {
        display: "flex", alignItems: "center", gap: "8px", padding: "6px 12px 6px 6px", borderRadius: "999px",
        background: ACCENT, color: INK, font: "600 16px system-ui, sans-serif", whiteSpace: "nowrap",
        boxShadow: "0 2px 10px rgba(0,0,0,0.5)", left: "0px", top: "0px",
      });
      if (mark.number != null) pill.appendChild(badge(mark.number));
      else pill.style.paddingLeft = "12px";
      pill.appendChild(document.createTextNode(mark.label));
      // Labels go towards the middle of the window, where there is room.
      const middle = mark.area ? mark.area.x + mark.area.width / 2 : x + w / 2;
      const side = middle > innerWidth / 2 ? "left" : "right";
      const area = mark.area ?? { x, width: w };
      labels[side].push({ pill, outline, area });
    } else if (mark.number != null) {
      place(badge(mark.number), {
        left: `${x - 12}px`, top: `${y - 12}px`, boxShadow: "0 0 0 2px " + ACCENT,
      });
    }
  }
  for (const [side, list] of Object.entries(labels)) {
    list.sort((a, b) => a.outline.y - b.outline.y);
    let bottom = -Infinity;
    for (const { pill, outline, area } of list) {
      const pw = pill.offsetWidth, ph = pill.offsetHeight;
      let left = side === "left" ? Math.min(area.x, outline.x) - GAP - pw : Math.max(area.x + area.width, outline.x + outline.w) + GAP;
      left = Math.min(Math.max(left, 8), innerWidth - pw - 8);
      // Stacked labels on one side never overlap.
      const top = Math.max(outline.y + outline.h / 2 - ph / 2, bottom + 10, 8);
      bottom = top + ph;
      pill.style.left = `${left}px`;
      pill.style.top = `${top}px`;
      const fromX = side === "left" ? left + pw : left;
      const fromY = top + ph / 2;
      // A label pushed below (or above) its element points at that edge, so its arrow does not
      // cross the elements beside it.
      let toX = side === "left" ? outline.x - 2 : outline.x + outline.w + 2;
      let toY = outline.y + outline.h / 2;
      if (fromY > outline.y + outline.h) {
        toX = outline.x + outline.w / 2;
        toY = outline.y + outline.h + 2;
      } else if (fromY < outline.y) {
        toX = outline.x + outline.w / 2;
        toY = outline.y - 2;
      }
      const line = document.createElementNS("http://www.w3.org/2000/svg", "line");
      for (const [k, v] of Object.entries({ x1: fromX, y1: fromY, x2: toX, y2: toY }))
        line.setAttribute(k, String(v));
      line.setAttribute("stroke", ACCENT);
      line.setAttribute("stroke-width", "3");
      line.setAttribute("marker-end", "url(#docs-arrow)");
      svg.appendChild(line);
    }
  }
  const boxes = [...layer.children].filter((el) => el !== svg).map((el) => el.getBoundingClientRect());
  return {
    left: Math.min(...boxes.map((b) => b.left)),
    top: Math.min(...boxes.map((b) => b.top)),
    right: Math.max(...boxes.map((b) => b.right)),
    bottom: Math.max(...boxes.map((b) => b.bottom)),
  };
}

function union(a, b) {
  if (!a) return b;
  if (!b) return a;
  return {
    left: Math.min(a.left, b.left), top: Math.min(a.top, b.top),
    right: Math.max(a.right, b.right), bottom: Math.max(a.bottom, b.bottom),
  };
}

async function takeShot(page, job, marks, file) {
  // No hover highlight on whatever was clicked last.
  if (!marks.hovering) await page.mouse.move(1, 1);
  await page.waitForTimeout(400);
  let drawn = null;
  if (marks.list.length > 0) {
    const resolved = [];
    for (const mark of marks.list) {
      const found = await visible(page, mark.target);
      const box = await found.boundingBox();
      // Labels line up outside the editor area the element is in, so they cover none of it.
      const area = await found.evaluate((el) => {
        const r = el.closest("[data-docs-region]")?.getBoundingClientRect();
        return r ? { x: r.x, width: r.width } : null;
      });
      resolved.push({ box, area, number: mark.number, label: mark.label });
    }
    drawn = await page.evaluate(
      `(${drawMarks.toString().replaceAll("MARK_PADDING_PX", String(MARK_PADDING))})(${JSON.stringify(resolved)})`,
    );
  }
  let area = null;
  if (job.crop && job.crop !== "auto") {
    const region = page.locator(`[data-docs-region="${job.crop}"]`);
    if ((await region.count()) === 0) throw new Error(`the editor has no ${job.crop} area on screen`);
    const box = await region.first().boundingBox();
    area = { left: box.x, top: box.y, right: box.x + box.width, bottom: box.y + box.height };
  }
  if (drawn) {
    // Padding only where the marks reach past the area, so a crop to an area stays clean at its
    // other edges.
    const base = area;
    const pad = (beyond) => (!base || beyond ? CROP_PADDING : 0);
    const padded = {
      left: drawn.left - pad(base && drawn.left < base.left),
      top: drawn.top - pad(base && drawn.top < base.top),
      right: drawn.right + pad(base && drawn.right > base.right),
      bottom: drawn.bottom + pad(base && drawn.bottom > base.bottom),
    };
    area = union(area, padded);
  }
  const path = join(job.folder, file);
  if (area) {
    const left = Math.max(0, Math.floor(area.left)), top = Math.max(0, Math.floor(area.top));
    const right = Math.min(VIEWPORT.width, Math.ceil(area.right));
    const bottom = Math.min(VIEWPORT.height, Math.ceil(area.bottom));
    await page.screenshot({
      path, animations: "disabled", clip: { x: left, y: top, width: right - left, height: bottom - top },
    });
  } else {
    await page.screenshot({ path, animations: "disabled" });
  }
  await page.evaluate(() => document.querySelector("[data-docs-marks]")?.remove());
  const drawnMarks = marks.list
    .filter((mark) => mark.label || mark.number != null)
    .map((mark) => ({ number: mark.number ?? null, label: mark.label ?? "" }));
  marks.list = [];
  return drawnMarks;
}

async function runSteps(page, job) {
  const shots = [];
  const marks = { list: [], hovering: false };
  let pending = true; // something to picture since the last shot
  const shoot = async (caption) => {
    const file = shots.length === 0 ? "shot.png" : `shot${shots.length + 1}.png`;
    const drawn = await takeShot(page, job, marks, file);
    shots.push({ file, caption, marks: drawn });
    marks.hovering = false;
    pending = false;
  };
  for (const step of job.steps) {
    try {
      switch (step.action) {
        case "click":
          await (await visible(page, step.target)).click();
          break;
        case "hover":
          await (await visible(page, step.target)).hover();
          marks.hovering = true;
          break;
        case "select":
          await (await visible(page, step.target)).selectOption(step.value);
          break;
        case "fill":
          await (await visible(page, step.target)).fill(step.value);
          break;
        case "press":
          await page.keyboard.press(step.key);
          break;
        case "mark":
          marks.list.push(step);
          break;
        case "shot":
          await shoot(step.caption);
          continue;
      }
      if (step.action !== "mark" && step.action !== "hover") marks.hovering = false;
      pending = true;
      // Let the editor answer the edit before the next step looks for what it shows.
      if (step.action !== "mark") await page.waitForTimeout(150);
    } catch (error) {
      throw new Error(`step "${step.line}": ${String(error.message ?? error).split("\n")[0]}`);
    }
  }
  if (pending || shots.length === 0) await shoot("");
  return shots;
}

const jobs = JSON.parse(readFileSync(process.argv[2], "utf8"));
const browser = await chromium.launch({ headless: process.env.FAIRYFLOW_HEADED !== "1" });
const results = [];
for (const job of jobs) {
  const page = await browser.newPage({
    viewport: VIEWPORT,
    deviceScaleFactor: job.scale * DENSITY,
    colorScheme: "dark",
  });
  try {
    await page.goto(job.url);
    await page.locator("[data-scene-row]").first().waitFor({ timeout: 15000 });
    // The first full frame of the slide is on the canvas.
    await page.waitForFunction(
      () => {
        const canvas = document.querySelector("[data-testid=slide-canvas]");
        return canvas !== null && canvas.width > 300;
      },
      null,
      { timeout: 15000 },
    );
    if (job.typed) {
      await page.getByTestId("console-prompt").locator(".cm-content").click();
      await page.keyboard.insertText(job.typed);
      // Let the dry-run highlight settle.
      await page.waitForTimeout(300);
    }
    results.push({ ok: true, shots: await runSteps(page, job) });
  } catch (error) {
    results.push({ ok: false, error: String(error.message ?? error).split("\n")[0] });
  } finally {
    await page.close();
  }
}
await browser.close();
process.stdout.write(JSON.stringify(results));
