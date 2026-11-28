import type { ReactNode } from "react";
import { send } from "../connection/client";
import type { CodeLocation } from "../connection/generated/CodeLocation";
import { linkParts } from "./linkParts";

/** A place in the project's code, opened in the program for Python files (feature 029). */
export function CodeLink({ location, children }: { location: CodeLocation; children: ReactNode }) {
  return (
    <button
      type="button"
      data-testid="code-link"
      title={`Open ${location.file}:${location.line}`}
      className="cursor-pointer text-left underline"
      onClick={() => send({ type: "open_code", file: location.file, line: location.line })}
    >
      {children}
    </button>
  );
}

/** An error whose mentions of `locations` are links. */
export function LinkedText({ text, locations }: { text: string; locations: CodeLocation[] }) {
  if (locations.length === 0) return text;
  return linkParts(text, locations).map((part, index) =>
    part.location ? (
      <CodeLink key={index} location={part.location}>
        {part.text}
      </CodeLink>
    ) : (
      <span key={index}>{part.text}</span>
    ),
  );
}
