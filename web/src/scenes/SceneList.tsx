import { CopyIcon, DotsSixVerticalIcon, PlusIcon } from "@phosphor-icons/react";
import { type KeyboardEvent, useEffect, useRef } from "react";
import { type NodeRendererProps, Tree, type TreeApi } from "react-arborist";
import { InlineRename } from "../app/InlineRename";
import { renameRegistry } from "../app/renameRegistry";
import { useElementSize } from "../app/useElementSize";
import { send } from "../connection/client";
import type { SceneRow } from "../connection/generated/SceneRow";
import { useEditor } from "../connection/store";
import { addScene, duplicateScene, pendingName } from "./commands";
import { SceneMenu } from "./SceneMenu";

function Row({ node, style, dragHandle }: NodeRendererProps<SceneRow>) {
  const scene = node.data;
  const current = useEditor((s) => s.currentScene === scene.id);
  const renameError = useEditor((s) =>
    s.renameError?.target === "scene" && s.renameError.id === scene.id ? s.renameError : null,
  );
  return (
    <div
      ref={dragHandle}
      style={style}
      data-scene-row={scene.name}
      data-current={current || undefined}
      onClick={() => send({ type: "open_scene", id: scene.id })}
      className={`group flex h-[26px] cursor-default items-center gap-2 rounded-sm px-1 select-none ${
        current ? "bg-accent-800 text-accent-100" : "text-neutral-300"
      }`}
    >
      <DotsSixVerticalIcon size={12} className="shrink-0 text-neutral-600" />
      <span className="w-4 shrink-0 text-neutral-500">{node.rowIndex! + 1}</span>
      {node.isEditing ? (
        <InlineRename
          value={renameError?.name ?? scene.name}
          error={renameError?.message}
          onCommit={(name) => {
            useEditor.setState({ renameError: null });
            node.submit(name);
          }}
          onCancel={() => {
            useEditor.setState({ renameError: null });
            node.reset();
          }}
        />
      ) : (
        <span className="flex-1 truncate">{scene.name}</span>
      )}
      {!node.isEditing && (
        <span
          className={`shrink-0 items-center gap-1 ${current ? "flex" : "hidden group-hover:flex"}`}
        >
          <button
            aria-label="Duplicate scene"
            className="grid h-[20px] w-[20px] place-items-center rounded-sm text-accent-300 hover:bg-neutral-800"
            onClick={(event) => {
              event.stopPropagation();
              duplicateScene(scene.id);
            }}
          >
            <CopyIcon size={14} />
          </button>
          <SceneMenu id={scene.id} />
        </span>
      )}
    </div>
  );
}

function blockListKeys(event: KeyboardEvent) {
  if (!(event.target instanceof HTMLInputElement)) event.stopPropagation();
}

export function SceneList() {
  const scenes = useEditor((s) => s.scenes);
  const currentScene = useEditor((s) => s.currentScene);
  const setFocusArea = useEditor((s) => s.setFocusArea);
  const container = useRef<HTMLDivElement>(null);
  const api = useRef<TreeApi<SceneRow> | null>(null);
  const size = useElementSize(container);
  const previousScene = useRef(currentScene);

  // A refused name goes back into the field, to be corrected there.
  const renameError = useEditor((s) => s.renameError);
  useEffect(() => {
    if (renameError?.target === "scene") void api.current?.edit(renameError.id);
  }, [renameError]);

  useEffect(() => {
    renameRegistry.scene = (id) => void api.current?.edit(id);
  }, []);

  // After an add or duplicate, the server makes the new scene current.
  useEffect(() => {
    if (pendingName.expected && scenes.some((s) => s.id === currentScene)) {
      if (previousScene.current !== currentScene) {
        pendingName.expected = false;
        setTimeout(() => void api.current?.edit(currentScene), 0);
      }
    }
    previousScene.current = currentScene;
  }, [scenes, currentScene]);

  return (
    <section
      data-docs-region="scenes"
      className="flex h-[210px] shrink-0 flex-col gap-[6px] border-b border-neutral-800 p-[10px]"
      onPointerDownCapture={() => setFocusArea("scenes")}
    >
      <div className="flex items-center justify-between">
        <div
        role="heading"
        aria-level={2}
        className="text-[11px] tracking-[.06em] text-neutral-400 uppercase"
      >
        Scenes
      </div>
        <button
          aria-label="New scene"
          title="New scene (Ctrl+N)"
          className="grid h-6 w-6 place-items-center rounded-sm text-neutral-300 hover:bg-neutral-800"
          onClick={addScene}
        >
          <PlusIcon size={14} />
        </button>
      </div>
      <div
        ref={container}
        className="min-h-0 flex-1"
        data-testid="scene-list"
        onKeyDownCapture={blockListKeys}
      >
        <Tree<SceneRow>
          ref={api}
          data={scenes}
          width={size.width}
          height={size.height}
          rowHeight={26}
          indent={0}
          disableMultiSelection
          disableDrop={({ parentNode }) => !parentNode.isRoot}
          onRename={({ id, name }) => {
            useEditor.setState({ pendingRename: { target: "scene", id, name } });
            send({ type: "rename_scene", id, name });
          }}
          onMove={({ dragIds, index }) => {
            const from = scenes.findIndex((s) => s.id === dragIds[0]);
            send({ type: "move_scene", id: dragIds[0], index: index > from ? index - 1 : index });
          }}
        >
          {Row}
        </Tree>
      </div>
    </section>
  );
}
