import { send } from "../connection/client";
import { CodeLink } from "./codeLinks";
import { useEditor } from "../connection/store";

export function Toasts() {
  const toasts = useEditor((s) => s.toasts);
  const remove = useEditor((s) => s.removeToast);
  return (
    <div className="pointer-events-none fixed bottom-4 left-1/2 z-50 flex -translate-x-1/2 flex-col gap-2">
      {toasts.map((toast) => (
        <div
          key={toast.id}
          role="status"
          className="pointer-events-auto flex items-center gap-3 rounded-lg bg-surface px-3 py-2"
          style={{
            boxShadow: "var(--shadow-md)",
            color: toast.level === "warning" ? "oklch(0.82 0.11 80)" : "var(--color-neutral-100)",
          }}
        >
          <span>{toast.text}</span>
          {toast.location && (
            <CodeLink location={toast.location}>
              {toast.location.file}:{toast.location.line}
            </CodeLink>
          )}
          {toast.action === "undo" && (
            <button
              className="btn btn-ghost"
              onClick={() => {
                send({ type: "undo" });
                remove(toast.id);
              }}
            >
              Undo
            </button>
          )}
          {toast.action === "trust_project" && (
            <button
              className="btn btn-ghost"
              onClick={() => {
                send({ type: "trust_project" });
                remove(toast.id);
              }}
            >
              Trust project code
            </button>
          )}
          {toast.action === "update_stale" && (
            <button
              className="btn btn-ghost"
              onClick={() => {
                send({ type: "console_run", text: "ff2.update_stale()" });
                remove(toast.id);
              }}
            >
              Update all
            </button>
          )}
        </div>
      ))}
    </div>
  );
}
