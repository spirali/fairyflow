import type { CodeLocation } from "../connection/generated/CodeLocation";

export interface LinkPart {
  text: string;
  /** Set when the text names this place. */
  location?: CodeLocation;
}

/** How errors name a place: a traceback's `File "a.py", line 3, …`, or `(a.py:3)`. */
const PLACE = /File "([^"\n]+)", line (\d+)[^\n]*|(?<=\()([^()\n]+\.py):(\d+)(?=\))/g;

/** `text` cut at its mentions of `locations`. Other places stay plain text. */
export function linkParts(text: string, locations: CodeLocation[]): LinkPart[] {
  const parts: LinkPart[] = [];
  let done = 0;
  for (const found of text.matchAll(PLACE)) {
    const file = found[1] ?? found[3];
    const line = Number(found[2] ?? found[4]);
    const location = locations.find((l) => l.file === file && l.line === line);
    if (!location) continue;
    if (found.index > done) parts.push({ text: text.slice(done, found.index) });
    parts.push({ text: found[0], location });
    done = found.index + found[0].length;
  }
  if (done < text.length) parts.push({ text: text.slice(done) });
  return parts;
}
