import type { ReactNode } from "react";
import type { RowSource } from "../connection/generated/RowSource";

/** Where an inherited value comes from, as its hover text says it. */
export function sourceTitle(source: RowSource, from: string | null): string | undefined {
  if (source !== "inherited") return undefined;
  return from === null ? "built-in" : `from ${from}`;
}

/** A value of a row, or of one part of it: dimmed when it is inherited, naming where from. */
export function Sourced({
  member,
  source,
  from,
  children,
}: {
  member: string;
  source: RowSource;
  from: string | null;
  children: ReactNode;
}) {
  return (
    <div
      className={`min-w-0 ${source === "inherited" ? "[&_input]:text-neutral-500 [&_select]:text-neutral-500" : ""}`}
      data-part={member}
      data-source={source}
      title={sourceTitle(source, from)}
    >
      {children}
    </div>
  );
}
