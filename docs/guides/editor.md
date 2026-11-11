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
| Properties | Everything about the selection: values, keyframes, relations, lifetime and layout. See [The Properties panel](#the-properties-panel). |
| Console | Python commands that edit the document. See [The console](console.md). |
| Segment strip | One thumbnail per segment. Click to jump. |
| Timeline | The keyframes of the current segment. Scrub, play the segment, and toggle record mode. |

## Tools

The toolbar's select tool (V) selects and drags, and the rectangle tool (R) draws rectangles.
The arrow tool (A) draws arrows, and the pen (P) draws Bézier paths; see
[Paths and arrows](paths-arrows.md). **New drawing** creates a Krita drawing (see
[Images and drawings](images.md)).

- **Attaching arrow ends:** hold Ctrl while drawing an arrow or dragging one of its ends. Anchor
  dots appear on nearby elements and tags, and releasing on one attaches the end there.
- **Node editing:** double-click a path or arrow, or press Enter with it selected, to drag its nodes
  and handles. S switches the selected nodes between smooth and corner, Delete removes them, a
  double-click on a segment adds a node, and Escape stops editing.

!!! todo "Tools still to come"
    The ellipse, line, text, code and image tools are shown but not available yet; create those
    elements from the console for now. Snapping whole elements while dragging is planned.

## Selecting and dragging

- Click to select. Shift+click (or Ctrl+click) adds to the selection.
- To select by a rule, use the console: `scene.find(lambda e: e.y > 500).select()`.
- Clicking a child of a group selects the outermost group. To reach a child, pick it in the
  element tree.
- Dragging an element that is placed by a relation fixes it in place. Hold Alt while dragging to
  keep the relation and change only its offset.
- Esc cancels a drag.
- Clicks pass through the transparent parts of images.

## The Properties panel

The panel on the right shows everything about the selection, and every change made there is a
console command: it is checked as the console checks it, echoed in the console as `# …`, and undone
in one step.

```ff2-shot show_code="false"
box = Rect(x=160, y=200, w=420, h=260, corner_radius=20, name="box")
label = Text("<text size='64'>Hello</text>")
label.left = box.right + (40, 0)
box.select()
```

- **Values:** type and press Enter, or Escape to keep the old value. Up and Down step a number
  (Shift for ten steps), and dragging a field's label sideways changes it live; either way the
  change is one undo step. A value that is not valid is refused under the field with the
  console's message.
- **Sizes:** a width or height has a unit menu: pixels, `fill`, or a fraction of the parent with
  an offset. Typing `fill` or `rel(0.5, -40)` works too.
- **Keyframes:** a filled ◆ means the playhead is on a keyframe, and an edit changes that key; a
  hollow ◆ means it is between keyframes, and an edit shifts the whole track (the hint says by how
  much). With record on, an edit makes a key. Click ◆ for the next keyframe; right-click it to clear
  the track.
- **Relations:** a position placed by a relation shows `ƒ box.right + (40, 0)`. Click it to change
  the anchor, the offset, or what it refers to (Pick, then click an element, a tag or a code line),
  to type the expression, or to bake it into a fixed position. A fixed position's
  "→ make relative" starts a relation that keeps the element where it is.
- **Lifetime:** when the element is born and dies, and its fades, with Born here + fade, Born here,
  Dies here and Always.
- **Several elements:** align and distribute buttons, center on slide, and the properties they
  share ("mixed" when they differ). Buttons that cannot work, such as aligning a child of a column,
  say why.
- **Groups:** direction (none, row, column), size, padding, alignment, gap and the children in
  order (drag to reorder). A child of a row or column chooses how it lines up across.

The console members the panel uses are the same ones you type. For example, the offset field of
a relation runs:

```ff2
box = Rect(x=160, y=200, w=420, h=260, name="box")
label = Text("Hello")
label.left = box.right + (40, 0)
label.offset = (60, 0)
```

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
