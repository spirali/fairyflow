---
icon: lucide/layout-dashboard
---

# The editor

```bash
ff2 open my_talk
```

opens the editor in a browser window, served by the `ff2` process. Stop it with Ctrl+C in the
terminal. Closing the window leaves it running, and running the command again reopens the window.
A project opened in a second window takes over, and the first window says so.

```ff2-shot show_code="false"
Text("<text size='88' weight='bold'>The editor</text>", x=160, y=140)
box = Rect(x=160, y=420, w=420, h=260, corner_radius=20, name="box")
Ellipse(x=700, y=420, w=260, h=260, fill="#f5c542")
cue()
box.select()
```

## Areas

| Area | What it holds |
|---|---|
| Scenes | The project's scenes in order. Drag to reorder; add, duplicate, rename and delete. |
| Elements | The current scene's element tree with IDs, names and lifetimes. Selection follows the canvas. |
| Canvas | The slide at the playhead. Select, drag and draw here. |
| Properties | The selected element's properties, such as a text's source or an image's file. |
| Console | Python commands that edit the document. See [The console](console.md). |
| Segment strip | One thumbnail per segment. Click to jump. |
| Timeline | The keyframes of the current segment. Scrub, play the segment, and toggle record mode. |

## Tools

The toolbar's select tool (V) selects and drags, and the rectangle tool (R) draws rectangles.
**New drawing** creates a Krita drawing (see [Images and drawings](images.md)).

!!! todo "Tools still to come"
    The ellipse, line, text, code and image tools are shown but not available yet; create those
    elements from the console for now. The arrow and path (pen) tools arrive with
    [paths and arrows](paths-arrows.md) in M6. Snapping while dragging is planned.

## Selecting and dragging

- Click to select. Shift+click (or Ctrl+click) adds to the selection.
- To select by a rule, use the console: `scene.find(lambda e: e.y > 500).select()`.
- Clicking a child of a group selects the outermost group. To reach a child, pick it in the
  element tree.
- Dragging an element that is placed by a relation fixes it in place. Hold Alt while dragging to
  keep the relation and change only its offset.
- Esc cancels a drag.
- Clicks pass through the transparent parts of images.

## Editing text and code

Double-click a text or code element to edit its source in the Properties panel. The canvas updates
as you type, and the whole edit is one undo step. Ctrl+T or Alt+T wraps the selected words in a
tag (browsers keep Ctrl+T for themselves in an ordinary window).

## Undo

Undo (Ctrl+Z) and redo (Ctrl+Shift+Z) are linear, and cover mouse edits, console commands and
changes made on disk, such as a `git checkout`, alike. Image files are outside the document: undo
never changes them.

## Problems

The warning count in the top bar lists what needs attention, such as an image file that is
missing or broken. The slide keeps the last good version of an image until the file is fixed.

See [Keyboard shortcuts](../shortcuts.md) for every key.
