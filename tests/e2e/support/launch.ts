import { type ChildProcess, spawn } from "node:child_process";
import { cpSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";

export const repoRoot = resolve(__dirname, "../../..");

// Editors must not outlive a failed test.
const running = new Set<ChildProcess>();
process.on("exit", () => {
  for (const child of running) child.kill("SIGKILL");
});

export interface Editor {
  url: string;
  project: string;
  stop(): Promise<void>;
  /** Freezes the editor process, like a hung server (feature 015, US5). */
  pause(): void;
  resume(): void;
}

export function tempProject(): string {
  return join(mkdtempSync(join(tmpdir(), "ff2-e2e-")), "talk");
}

/** Copies a fixture project folder to a temporary location. */
export function projectFromFixture(name: string): string {
  const target = tempProject();
  cpSync(join(repoRoot, "tests/fixtures", name), target, { recursive: true });
  return target;
}

/** Runs `ff2 open <project> --no-browser` and resolves with the printed URL. */
export function launch(
  project: string = tempProject(),
  environment: Record<string, string> = {},
): Promise<Editor> {
  const child: ChildProcess = spawn(
    join(repoRoot, ".venv/bin/ff2"),
    ["open", project, "--no-browser", "--yes"],
    { stdio: ["ignore", "pipe", "inherit"], env: { ...process.env, ...environment } },
  );
  running.add(child);
  child.once("exit", () => running.delete(child));
  return new Promise((resolvePromise, reject) => {
    const lines = createInterface({ input: child.stdout! });
    const earlyExit = (code: number | null) => reject(new Error(`editor exited early: ${code}`));
    child.once("exit", earlyExit);
    lines.once("line", (line) => {
      const url = line.match(/http:\/\/\S+/)?.[0];
      if (!url) return reject(new Error(`no URL in: ${line}`));
      child.removeListener("exit", earlyExit);
      resolvePromise({
        url,
        project,
        stop: () =>
          new Promise((done) => {
            child.once("exit", () => done());
            child.kill("SIGTERM");
          }),
        pause: () => child.kill("SIGSTOP"),
        resume: () => child.kill("SIGCONT"),
      });
    });
  });
}
