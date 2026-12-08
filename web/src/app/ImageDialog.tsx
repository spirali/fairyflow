import { ImageIcon, MagnifyingGlassIcon, PaintBrushIcon, UploadSimpleIcon, XIcon } from "@phosphor-icons/react";
import { Dialog } from "radix-ui";
import { type DragEvent, type KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { importFile, send } from "../connection/client";
import { useEditor } from "../connection/store";
import { DANGER } from "../elements/FileStatus";

const BUTTON = { height: 26, padding: "0 12px", fontSize: 11.5 };

/** Shows paths relative to `assets/`, as the list does. */
function shown(path: string): string {
  return path.startsWith("assets/") ? path.slice("assets/".length) : path;
}

/**
 * The image tool's dialog (design addendum "Image dialog"): files in `assets/` with a
 * preview, a filter, a path for files elsewhere, and Import… (FR-005, FR-006, FR-006a).
 */
export function ImageDialog() {
  const open = useEditor((s) => s.imageDialogOpen);
  const assets = useEditor((s) => s.assets);
  const preview = useEditor((s) => s.assetPreview);
  const check = useEditor((s) => s.imageCheck);
  const [filter, setFilter] = useState("");
  const [highlight, setHighlight] = useState<string | null>(null);
  const [path, setPath] = useState("");
  const [importError, setImportError] = useState<string | null>(null);
  const [checking, setChecking] = useState<string | null>(null);
  /** A file just imported, highlighted once the new list arrives. */
  const [wanted, setWanted] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      send({ type: "list_assets" });
      setFilter("");
      setPath("");
      setImportError(null);
      setChecking(null);
      useEditor.setState({ imageCheck: null, assetPreview: null });
    }
  }, [open]);

  const files = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    return (assets ?? []).filter((f) => f.path.toLowerCase().includes(needle));
  }, [assets, filter]);

  useEffect(() => {
    if (wanted && files.some((f) => f.path === wanted)) {
      setHighlight(wanted);
      setWanted(null);
    } else if (!wanted && !files.some((f) => f.path === highlight)) {
      setHighlight(files[0]?.path ?? null);
    }
  }, [files, highlight, wanted]);

  useEffect(() => {
    if (open && highlight) send({ type: "asset_preview", path: highlight });
  }, [open, highlight]);

  // A typed path is placed once the editor says it can read it.
  useEffect(() => {
    if (checking && check?.path === checking) {
      setChecking(null);
      if (!check.error) choose(checking);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [check, checking]);

  const choose = (chosen: string) => {
    // Placed at once, at its own size, into the selected row or column or centered.
    send({ type: "place_image", path: chosen });
    useEditor.setState({ imageDialogOpen: false });
    useEditor.getState().setTool("select");
  };
  const cancel = () => {
    useEditor.setState({ imageDialogOpen: false });
    useEditor.getState().setTool("select");
  };
  const place = () => {
    if (path.trim()) {
      setChecking(path.trim());
      send({ type: "check_image", path: path.trim() });
    } else if (highlight) {
      choose(highlight);
    }
  };
  const importFiles = async (list: File[]) => {
    setImportError(null);
    const results = await Promise.all(list.map((file) => importFile(file)));
    const errors = results.flatMap((r) => (r.error ? [r.error] : []));
    if (errors.length) setImportError(errors.join(" "));
    const copied = results.flatMap((r) => (r.path ? [r.path] : []));
    send({ type: "list_assets" });
    if (copied.length) {
      setFilter("");
      setWanted(copied[0]);
    }
  };
  const onListKey = (event: KeyboardEvent) => {
    const index = files.findIndex((f) => f.path === highlight);
    if (event.key === "ArrowDown") setHighlight(files[Math.min(index + 1, files.length - 1)]?.path ?? null);
    else if (event.key === "ArrowUp") setHighlight(files[Math.max(index - 1, 0)]?.path ?? null);
    else if (event.key === "Enter") place();
    else return;
    event.preventDefault();
  };
  const onDrop = (event: DragEvent) => {
    if (!event.dataTransfer.files.length) return;
    event.preventDefault();
    void importFiles(Array.from(event.dataTransfer.files));
  };
  const typedError = check && check.path === path.trim() ? check.error : null;
  const shownPreview = preview && preview.path === highlight ? preview : null;

  return (
    <Dialog.Root open={open} onOpenChange={(next) => !next && cancel()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/30" />
        <Dialog.Content
          data-testid="image-dialog"
          aria-describedby={undefined}
          onDragOver={(event) => event.preventDefault()}
          onDrop={onDrop}
          className="fixed top-1/2 left-1/2 z-50 flex h-[440px] w-[560px] max-w-[calc(100vw-32px)] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-[14px] bg-surface p-[14px] text-[12px] text-neutral-300"
          style={{ boxShadow: "var(--shadow-lg)" }}
        >
          <header className="flex items-center">
            <Dialog.Title className="m-0 flex-1 text-[13px] text-neutral-100">Place image</Dialog.Title>
            <button type="button" aria-label="Close" onClick={cancel} className="text-neutral-400">
              <XIcon size={14} />
            </button>
          </header>
          <div className="grid min-h-0 flex-1 gap-3" style={{ gridTemplateColumns: "minmax(0,1fr) 200px" }}>
            <div className="flex min-h-0 flex-col gap-2">
              <label className="flex h-[24px] items-center gap-2 rounded-sm border border-neutral-700 bg-bg px-2">
                <MagnifyingGlassIcon size={12} className="text-neutral-500" />
                <input
                  autoFocus
                  aria-label="Filter assets"
                  placeholder="Filter assets/"
                  value={filter}
                  onChange={(e) => setFilter(e.target.value)}
                  onKeyDown={onListKey}
                  className="min-w-0 flex-1 bg-transparent text-neutral-100 outline-none"
                />
              </label>
              <div role="listbox" data-testid="asset-list" className="min-h-0 flex-1 overflow-y-auto">
                {assets !== null && files.length === 0 && (
                  <p className="m-0 p-2 text-neutral-500">
                    {assets.length === 0
                      ? "No images in assets/ yet. Drop files here or use Import…"
                      : "No file matches."}
                  </p>
                )}
                {files.map((file) => {
                  const KindIcon = file.kind === "kra" || file.kind === "ora" ? PaintBrushIcon : ImageIcon;
                  const active = file.path === highlight;
                  return (
                    <div
                      key={file.path}
                      role="option"
                      aria-selected={active}
                      data-asset={file.path}
                      onClick={() => setHighlight(file.path)}
                      onDoubleClick={() => choose(file.path)}
                      className={`flex h-[24px] cursor-default items-center gap-2 rounded-sm px-2 font-mono text-[11px] ${
                        active ? "bg-accent-900 text-accent-100" : ""
                      }`}
                    >
                      <KindIcon size={12} className="shrink-0" />
                      <span className="truncate">{shown(file.path)}</span>
                    </div>
                  );
                })}
              </div>
            </div>
            <div className="flex flex-col gap-2">
              <div
                data-testid="asset-preview"
                className="grid h-[160px] w-[200px] place-items-center overflow-hidden rounded-sm"
                style={{
                  backgroundImage:
                    "conic-gradient(var(--color-neutral-800) 25%, var(--color-neutral-900) 0 50%, var(--color-neutral-800) 0 75%, var(--color-neutral-900) 0)",
                  backgroundSize: "16px 16px",
                }}
              >
                {shownPreview?.png && (
                  <img
                    alt=""
                    src={`data:image/png;base64,${shownPreview.png}`}
                    className="max-h-full max-w-full object-contain"
                  />
                )}
              </div>
              {shownPreview && (
                <p className="m-0 text-[11px] text-neutral-400">
                  {shownPreview.error ??
                    `${Math.round(shownPreview.w)} × ${Math.round(shownPreview.h)} px · ${
                      files.find((f) => f.path === highlight)?.kind ?? ""
                    }`}
                </p>
              )}
            </div>
          </div>
          <label className="flex items-center gap-2">
            <span className="text-neutral-400">Elsewhere</span>
            <input
              aria-label="Path to a file elsewhere"
              placeholder="Path to a file (relative or absolute)"
              value={path}
              onChange={(e) => setPath(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  place();
                }
              }}
              className="h-[26px] min-w-0 flex-1 rounded-sm border border-neutral-700 bg-bg px-2 font-mono text-[11px] text-neutral-100 outline-none focus:border-accent"
            />
          </label>
          {(typedError || importError) && (
            <p role="alert" data-testid="image-dialog-error" className="m-0 text-[11px]" style={{ color: DANGER }}>
              {typedError ?? importError}
            </p>
          )}
          <footer className="flex items-center gap-2">
            <button
              type="button"
              className="btn btn-secondary flex items-center gap-1"
              style={BUTTON}
              onClick={() => fileInput.current?.click()}
            >
              <UploadSimpleIcon size={12} />
              Import…
            </button>
            <input
              ref={fileInput}
              data-testid="import-input"
              type="file"
              multiple
              accept=".png,.jpg,.jpeg,.svg,.svgz,.kra,.ora"
              className="hidden"
              onChange={(e) => {
                const list = Array.from(e.target.files ?? []);
                e.target.value = "";
                if (list.length) void importFiles(list);
              }}
            />
            <span className="flex-1" />
            <button type="button" className="btn btn-ghost" style={BUTTON} onClick={cancel}>
              Cancel
            </button>
            <button
              type="button"
              className="btn btn-primary"
              style={BUTTON}
              disabled={!highlight && !path.trim()}
              onClick={place}
            >
              Place
            </button>
          </footer>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
