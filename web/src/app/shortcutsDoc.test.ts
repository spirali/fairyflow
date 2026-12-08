// `docs/shortcuts.md` lists the keys `handleShortcut()` handles: every one, and nothing else.
// Every key with every set of modifiers is pressed in several editor states, and what it does
// (the messages sent and the editor state it changes) is recorded. A key that does the same as
// one with fewer modifiers, such as Ctrl+Shift+C for Ctrl+C, counts as that one.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it, vi } from "vitest";

const sent: unknown[] = [];
vi.mock("../connection/client", () => ({ send: (message: unknown) => sent.push(message) }));

const { handleShortcut } = await import("./useShortcuts");
const { useEditor } = await import("../connection/store");

const DOC = resolve(import.meta.dirname, "../../../docs/shortcuts.md");
// The page's tables for the keys `handleShortcut()` handles. The others (console, present
// window, player) belong to other components.
const SECTIONS = ["Editor", "Playback", "Timeline"];
// Documented keys that the focused editor handles, not `handleShortcut()`.
const ELSEWHERE = new Set([
  "Ctrl+S", // the project settings and prologue editors
  "Ctrl+T", // the text editor
  "Alt+T",
]);
// Handled keys the page describes in words rather than by name.
const IN_WORDS = new Set([
  // "With Shift, ten" in the `,` / `.` row. Shift+, types < on many layouts.
  "Shift+,",
  "Shift+.",
  "<",
  ">",
]);

const KEYS: [key: string, code?: string][] = [
  ..."abcdefghijklmnopqrstuvwxyz0123456789".split("").map((k): [string] => [k]),
  ...Array.from({ length: 12 }, (_, i): [string] => [`F${i + 1}`]),
  ["Enter"], ["Escape"], ["Delete"], ["Backspace"], ["Tab"], [" "],
  ["ArrowUp"], ["ArrowDown"], ["ArrowLeft"], ["ArrowRight"],
  ["PageUp"], ["PageDown"], ["Home"], ["End"],
  ["[", "BracketLeft"], ["]", "BracketRight"],
  [","], ["."], ["<"], [">"], ["/"], [";"], ["'"], ["-"], ["="],
];
const MODIFIERS = ["Ctrl", "Shift", "Alt"] as const;
const NAMES: Record<string, string> = {
  " ": "Space", Escape: "Esc", ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left",
  ArrowRight: "Right", PageUp: "PgUp", PageDown: "PgDn",
};

const base = {
  connection: "open",
  focusArea: "canvas",
  selection: ["rect1"],
  currentScene: "s1",
  scenes: [{ id: "s0" }, { id: "s1" }, { id: "s2" }],
  segments: [{}, {}, {}],
  currentSegment: 1,
  panel: { single: { kind: "rect" } },
} as const;
// Editor states in which keys do different things.
const STATES: Record<string, object> = {
  selected: base,
  "text selected": { ...base, panel: { single: { kind: "text" } } },
  "nothing selected": { ...base, selection: [], panel: null },
  "node tool": { ...base, tool: "node", nodeEdit: "path1" },
  pen: { ...base, tool: "pen" },
  "rect tool": { ...base, tool: "rect" },
  "scene list": { ...base, focusArea: "scenes" },
  timeline: { ...base, focusArea: "timeline", keySelection: [{}] },
};
const WATCHED = ["tool", "paletteOpen", "groupMenuOpen", "nodeEdit", "markup"] as const;

function name(modifiers: readonly string[], key: string): string {
  const shown = NAMES[key] ?? (key.length === 1 ? key.toUpperCase() : key);
  return [...modifiers, shown].join("+");
}

/** What pressing the key does in the state: `null` if it is not handled. */
function effect(state: object, modifiers: readonly string[], key: string, code?: string): string | null {
  const initial = useEditor.getState();
  useEditor.setState(state as never);
  sent.length = 0;
  const shifted = modifiers.includes("Shift") && key.length === 1 ? key.toUpperCase() : key;
  const event = new KeyboardEvent("keydown", {
    key: shifted,
    code,
    ctrlKey: modifiers.includes("Ctrl"),
    shiftKey: modifiers.includes("Shift"),
    altKey: modifiers.includes("Alt"),
  });
  const handled = handleShortcut(event);
  const after = useEditor.getState() as unknown as Record<string, unknown>;
  const changes = WATCHED.map((field) => after[field]);
  useEditor.setState(initial, true);
  return handled ? JSON.stringify([sent, changes]) : null;
}

function subsets<T>(items: readonly T[]): T[][] {
  return items.reduce<T[][]>((all, item) => [...all, ...all.map((s) => [...s, item])], [[]]);
}

/** Every key the editor handles, with the states in which it does something of its own. */
function handledKeys(): Map<string, string[]> {
  const found = new Map<string, string[]>();
  for (const [stateName, state] of Object.entries(STATES)) {
    for (const [key, code] of KEYS) {
      for (const modifiers of subsets(MODIFIERS)) {
        const own = effect(state, modifiers, key, code);
        if (own === null) continue;
        const sameAsFewer = modifiers.some(
          (m) => effect(state, modifiers.filter((n) => n !== m), key, code) === own,
        );
        if (sameAsFewer) continue;
        const keyName = name(modifiers, key);
        found.set(keyName, [...(found.get(keyName) ?? []), stateName]);
      }
    }
  }
  return found;
}

const COMBO =
  /^(?:(?:Ctrl|Shift|Alt)\+)*(?:[A-Z0-9]|F\d+|Enter|Esc|Delete|Backspace|Space|Tab|Home|End|PgUp|PgDn|Up|Down|Left|Right|[[\],.<>])$/;

/** The keys the page names in the key column of its tables in `SECTIONS`. */
function documentedKeys(): Set<string> {
  const keys = new Set<string>();
  let section = "";
  for (const line of readFileSync(DOC, "utf8").split("\n")) {
    if (line.startsWith("## ")) section = line.slice(3).trim();
    if (!SECTIONS.includes(section) || !line.startsWith("| ") || line.startsWith("| Key")) continue;
    // Split before removing the backticks, so that `,` stays a key.
    const cell = line.split("|")[1].trim();
    for (const part of cell.split(/,\s+|\s+\/\s+|\s+or\s+/)) {
      const token = part.trim().replaceAll("`", "").replace("Page Up", "PgUp").replace("Page Down", "PgDn");
      if (COMBO.test(token)) keys.add(token);
    }
  }
  return keys;
}

describe("docs/shortcuts.md", () => {
  const handled = handledKeys();
  const documented = documentedKeys();

  it("lists every key the editor handles", () => {
    const missing = [...handled].filter(([key]) => !documented.has(key) && !IN_WORDS.has(key));
    expect(missing.map(([key, states]) => `${key} (${states.join(", ")})`).join("; ")).toBe("");
  });

  it("lists no key the editor does not handle", () => {
    const extra = [...documented].filter((key) => !handled.has(key) && !ELSEWHERE.has(key));
    expect(extra.join("; ")).toBe("");
  });

  it("finds the keys at all", () => {
    expect(handled.has("Ctrl+Z") && handled.has("Space") && documented.has("Ctrl+K")).toBe(true);
  });
});
