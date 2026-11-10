import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { crc32, deflateSync } from "node:zlib";
import { type Page, expect } from "@playwright/test";
import { repoRoot, tempProject } from "./editor";

/** Bytes of a PNG filled with one opaque color. */
export function solidPng(width: number, height: number, rgb: number[]): Buffer {
  const chunk = (type: string, data: Buffer) => {
    const length = Buffer.alloc(4);
    length.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(body));
    return Buffer.concat([length, body, crc]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.writeUInt8(8, 8);
  header.writeUInt8(6, 9);
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array(width).fill([...rgb, 255]).flat())]);
  const pixels = Buffer.concat(Array(height).fill(row));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(pixels)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** Saves a file the way image editors do: written beside it, then renamed over it. */
export function saveLikeAnEditor(path: string, bytes: Buffer) {
  mkdirSync(dirname(path), { recursive: true });
  const temporary = `${path}.saving`;
  writeFileSync(temporary, bytes);
  renameSync(temporary, path);
}

export const RED = [220, 30, 30];
export const BLUE = [30, 30, 220];

/** A new project folder with `assets/a.png` in red. */
export function projectWithPng(): string {
  const root = tempProject();
  saveLikeAnEditor(join(root, "assets/a.png"), solidPng(32, 32, RED));
  return root;
}

export const fakeEditor = join(repoRoot, "tests/fixtures/editors/fake_editor.py");

export const prompt = (page: Page) => page.getByTestId("console-prompt").locator(".cm-content");
export const log = (page: Page) => page.getByTestId("console-log");

export async function run(page: Page, command: string) {
  await prompt(page).click();
  await page.keyboard.insertText(command);
  await page.keyboard.press("Shift+Enter");
  await expect(prompt(page)).not.toContainText(command.split("\n")[0]);
}

/** Programs named like real editors that run the stand-in and log their arguments. */
export class Programs {
  readonly bin: string;
  readonly log: string;

  constructor() {
    const folder = mkdtempSync(join(tmpdir(), "ff2-programs-"));
    this.bin = join(folder, "bin");
    mkdirSync(this.bin);
    this.log = join(folder, "calls.log");
  }

  add(name: string, exitCode: number | null = null): void {
    const exit = exitCode === null ? "" : `FF2_FAKE_EDITOR_EXIT=${exitCode} `;
    const script = join(this.bin, name);
    writeFileSync(
      script,
      `#!/bin/sh\nFF2_FAKE_EDITOR_LOG='${this.log}' ${exit}exec python3 '${fakeEditor}' "$@"\n`,
    );
    chmodSync(script, 0o755);
  }

  calls(): string[][] {
    if (!existsSync(this.log)) return [];
    return readFileSync(this.log, "utf8")
      .split("\n")
      .filter(Boolean)
      .map((line) => JSON.parse(line) as string[]);
  }

  /** Makes running stand-ins exit, and lets later ones run again. */
  quit(): void {
    writeFileSync(`${this.log}.quit`, "");
  }

  resume(): void {
    rmSync(`${this.log}.quit`, { force: true });
  }

  environment(configHome: string): Record<string, string> {
    // Only the stand-ins and the basics, so an installed Krita is never found.
    return { PATH: `${this.bin}:/usr/bin:/bin`, XDG_CONFIG_HOME: configHome };
  }
}
