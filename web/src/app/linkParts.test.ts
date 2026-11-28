import { describe, expect, it } from "vitest";
import { linkParts } from "./linkParts";

describe("links in errors (feature 029)", () => {
  const locations = [
    { file: "parts/a.py", line: 4 },
    { file: "prologue.py", line: 12 },
  ];

  it("links traceback frames and summaries in project code only", () => {
    const text =
      '  File "parts/a.py", line 4, in a\n  File "/usr/lib/json.py", line 9\nValueError (prologue.py:12)';
    const parts = linkParts(text, locations);
    expect(parts.map((p) => p.text).join("")).toBe(text);
    expect(parts.filter((p) => p.location).map((p) => p.text)).toEqual([
      'File "parts/a.py", line 4, in a',
      "prologue.py:12",
    ]);
  });

  it("leaves a place the server did not name as text", () => {
    expect(linkParts("no (other.py:1)", locations)).toEqual([{ text: "no (other.py:1)" }]);
  });
});
