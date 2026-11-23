import { describe, expect, it } from "vitest";
import { createMoveBatcher } from "./moveBatcher";

/** A batcher whose animation frames run when the test says so. */
function setup() {
  type Message = { type: string; x?: number; y?: number };
  const sent: Message[] = [];
  let frame: (() => void) | null = null;
  const batcher = createMoveBatcher<Message>(
    (message) => sent.push(message),
    (run) => {
      frame = run;
    },
  );
  const runFrame = () => {
    const run = frame;
    frame = null;
    run?.();
  };
  return { sent, batcher, runFrame };
}

const move = (x: number) => ({ type: "pointer_move" as const, x, y: 0, snap: false, constrain: false, alt: false });

describe("pointer move batching (feature 024, FR-007)", () => {
  it("sends one move per frame, the latest", () => {
    const { sent, batcher, runFrame } = setup();
    for (let x = 1; x <= 20; x++) batcher.move(move(x));
    expect(sent).toEqual([]);
    runFrame();
    expect(sent.map((m) => m.x)).toEqual([20]);
    runFrame();
    expect(sent).toHaveLength(1);
  });

  it("flushes the pending move before a release, so the release comes after it", () => {
    const { sent, batcher, runFrame } = setup();
    batcher.move(move(5));
    batcher.move(move(7));
    batcher.send({ type: "pointer_up", x: 7 });
    expect(sent.map((m) => [m.type, m.x])).toEqual([
      ["pointer_move", 7],
      ["pointer_up", 7],
    ]);
    runFrame();
    expect(sent).toHaveLength(2);
  });

  it("flushes before a press", () => {
    const { sent, batcher } = setup();
    batcher.move(move(3));
    batcher.send({ type: "pointer_down", x: 3 });
    expect(sent.map((m) => m.type)).toEqual(["pointer_move", "pointer_down"]);
  });
});
