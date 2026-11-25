import { send } from "../connection/client";
import type { ComponentView } from "../connection/generated/ComponentView";

/**
 * What the panel says at the top of a programmable component (feature 023): that its generator
 * is missing, or that its stored children differ from the generator's current code. "Update"
 * runs `s.regenerate()` in the console, so it is echoed; "Keep" leaves the stored children.
 */
export function ComponentNotice({ id, view }: { id: string; view: ComponentView }) {
  if (view.note) {
    return (
      <p data-testid="component-missing" className="m-0 text-[11.5px] text-warning">
        {view.note}
      </p>
    );
  }
  const stale = view.stale;
  if (!stale) return null;
  return (
    <div
      data-testid="component-stale"
      data-reason={stale.reason}
      className="flex flex-col gap-1.5 rounded-md border border-divider p-2 text-[11.5px]"
    >
      <p className="m-0 text-warning">{stale.text}</p>
      {stale.error && <pre className="m-0 whitespace-pre-wrap text-neutral-400">{stale.error}</pre>}
      {stale.reason !== "failed" && (
        <div className="flex gap-2">
          <button
            className="btn btn-ghost"
            data-testid="component-update"
            onClick={() => send({ type: "console_run", text: `${view.console_name}.regenerate()` })}
          >
            Update
          </button>
          <button
            className="btn btn-ghost"
            data-testid="component-keep"
            onClick={() => send({ type: "keep_stale", id })}
          >
            Keep
          </button>
        </div>
      )}
    </div>
  );
}
