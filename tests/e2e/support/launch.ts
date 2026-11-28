import { type ChildProcess, spawn } from "node:child_process";
import { cpSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";

export const repoRoot = resolve(__dirname, "../../..");

// Editors must not outlive a failed test.
const running = new Set<ChildProcess>();
process.on("exit", () => {
  for (const child of running) child.kill("SIGKILL");
});

/** Stops every editor still running, waiting for each to exit. */
export async function stopAll(): Promise<void> {
  await Promise.all(
    [...running].map(
      (child) =>
        new Promise<void>((done) => {
          if (child.exitCode !== null || child.signalCode !== null) return done();
          child.once("exit", () => done());
          // A paused editor (see `pause`) must be resumed to handle SIGTERM.
          child.kill("SIGCONT");
          child.kill("SIGTERM");
          setTimeout(() => child.kill("SIGKILL"), 5000).unref();
        }),
    ),
  );
}

export interface Editor {
  url: string;
  project: string;
  stop(): Promise<void>;
  /** Freezes the editor process, like a hung server (feature 015, US5). */
  pause(): void;
  resume(): void;
}

export function tempProject(): string {
  return join(mkdtempSync(join(tmpdir(), "fairyflow-e2e-")), "talk");
}

/** Copies a fixture project folder to a temporary location. */
export function projectFromFixture(name: string): string {
  const target = tempProject();
  cpSync(join(repoRoot, "tests/fixtures", name), target, { recursive: true });
  return target;
}

/** The header and event lines of `fairyflow open`, and the empty lines between them. */
const DISPLAY = /^( *(Fairy|Flow|Project|Editor|Address|Stopped\.|\d\d:\d\d:\d\d)( .*)?)?$/;

/** Runs `fairyflow open <project> --no-browser` and resolves with the printed URL. */
export function launch(
  project: string = tempProject(),
  environment: Record<string, string> = {},
): Promise<Editor> {
  const child: ChildProcess = spawn(
    join(repoRoot, ".venv/bin/fairyflow"),
    // A new project is dark here: the tests that look at colors are written for it.
    ["open", project, "--no-browser", "--yes", "--theme", "dark"],
    {
      stdio: ["ignore", "pipe", "pipe"],
      env: {
        ...process.env,
        // Playwright forces colour; the plain display is what the filter below knows.
        FORCE_COLOR: "",
        // Never the user's own data folder (trusted projects are recorded there).
        XDG_DATA_HOME: join(dirname(project), "data"),
        ...environment,
      },
    },
  );
  running.add(child);
  child.once("exit", () => running.delete(child));
  // Warnings and tracebacks reach the test's output; the terminal display would bury them.
  createInterface({ input: child.stderr! }).on("line", (line) => {
    if (!DISPLAY.test(line)) process.stderr.write(`${line}\n`);
  });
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
