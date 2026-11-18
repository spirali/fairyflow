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

| Tool | Key | What it does |
|---|---|---|
| Select | V | Selects and drags. A selected line, arrow or open path shows a handle at each end. |
| Node tool | N | Shows a path's nodes and handles at a click; drags move one node or handle, and a drag on a segment bends it. |
| Rectangle, ellipse | R, E | Drag a box, or click for a 200×100 shape. Shift makes a square or a circle. |
| Line | L | Drag from start to end, or click for a 200-unit line. Shift snaps to 45°. |
| Arrow, path | A, P | Draw arrows and Bézier paths. Lines, arrows and pen paths are all paths; see [Paths and arrows](paths-arrows.md). |
| Text, code | T, C | Click (or drag a box) and type: the element appears as you type and is kept when you leave the editor. Leaving with nothing typed leaves nothing. Clicking a text with the text tool edits it. |
| Image | I | Opens the image dialog: pick a file from `assets/`, or type a path to a file elsewhere (linked, not copied). Then click to place it at its own size, or drag a box to fit it. |

After one element the tool goes back to select. Press its key twice, or Shift-click its button, to
keep it: a dot on the button shows it is locked, and Escape or V releases it. Every element a tool
makes is echoed as the console command that makes the same element, such as
`Ellipse(x=100, y=100, w=300, h=150)`, and is one undo step.

**Dropping images:** drag image files from the desktop or a file manager onto the canvas, with any
tool. They are copied into `assets/` (a taken name gets a number: `logo2.png`; nothing is
overwritten) and placed side by side from where you drop. **Import…** in the image dialog copies
files the same way. Undo removes the image but keeps the copied file. Files over 50 MB are not
copied; type their path instead. **New drawing** creates a Krita drawing (see
[Images and drawings](images.md)).

**Commands (Ctrl+K)** lists the tools and the layout actions by their console names, such as
`grid() · Arrange in grid…`; type to filter and press Enter. **Ctrl+G** opens the group menu at the
selection: Group, Wrap in column, Wrap in row and Arrange in grid….

- **Attaching path ends:** hold Ctrl while drawing an arrow or dragging an end of any line, arrow or
  open path. Anchor dots appear on nearby elements and tags, and releasing on one attaches the end
  there.
- **Node tool:** press N, or double-click a path, or press Enter with it selected. Drag nodes and
  handles, or a segment to bend it. S switches the selected nodes between smooth and corner, Delete
  removes them, a double-click on a segment adds a node, and Escape goes back to select.

!!! todo "Still to come"
    Snapping whole elements while dragging is planned.

## Selecting and dragging

- Click to select. Shift+click (or Ctrl+click) adds to the selection.
- Drag from an empty part of the slide to select with a box: everything the box touches is
  selected. Hold Alt to select only what lies completely inside it, and Shift to add to the
  selection. Elements inside a group select the group, as a click does. Some Linux desktops use
  Alt+drag to move windows; GNOME and KDE use the Super key for that by default.
- To select by a rule, use the console: `scene.find(lambda e: e.y > 500).select()`.
- Clicking a child of a group selects the outermost group. To reach a child, pick it in the
  element tree.
- Dragging an element that is placed by a relation keeps the relation and changes only its
  offset, so it still follows its target. To fix it in place, use **Bake to absolute** in its
  relation popover.
- Hold Ctrl while dragging to drag copies and leave the originals in place. Releasing Ctrl before the
  mouse makes it an ordinary move again.
- Esc cancels a drag.
- Clicks pass through the transparent parts of images.

## Copying elements

Ctrl+D duplicates the selected elements: each copy lands exactly on its original, right after it in
the same parent, and is selected, so you can drag it away at once. With the scene list focused, or
nothing selected, Ctrl+D duplicates the scene as before.

Ctrl+C, Ctrl+X and Ctrl+V copy, cut and paste the selection, in the same scene or another one of the
open project. Paste puts the copies at the same places, after the selected element, or at the end
of the selected group, row or column, or at the end of the scene when nothing is selected. The
clipboard lives in the editor and is not shared with other programs or other projects. Copy
changes nothing, so it is not echoed or undone; the rest are echoed as `duplicate()`, `cut()` and
`paste()` and are one undo step each.

A copy has new IDs for every element, including a group's children. Relations among the copied
elements follow their copies, and a relation to an element that was not copied is kept in the same
scene. In another scene the target does not exist, so the relation becomes a fixed position and one
line says how many were fixed. A name is kept only where it is free. Keyframes belong to a
segment: in a scene with fewer segments, lifetimes are clamped to its last segment and keyframes in
segments it lacks are dropped, and the line says how many.

Copying a Krita drawing asks whether the copy gets its own `.kra` file or shares the original's;
sharing means editing one in Krita changes both. The console takes the same answer as
`drawings="copy"` or `drawings="share"`.

From the console, `duplicate()`, `copy()`, `cut()` and `copy_to(scene)` work on one element or a
collection, and `paste()` pastes the clipboard:

```ff2
a = Rect(x=300, y=360, w=240, h=240, name="box")
a.duplicate().move(300, 0)
other = project.add_scene("elsewhere")
a.copy_to(other)
```

## Element order

Later elements in the element tree paint on top, and in a row or column they are the slots.
Drag rows in the tree to reorder: between two rows, onto a group (it becomes the last child), or out
of a group (the element keeps its place on the slide). Dragging a selected row moves the whole
selection, keeping its order. Esc cancels the drag.

With the canvas or the tree focused, Ctrl+] sends the selection forward one place, Ctrl+[ sends it
backward, and with Shift they go to the front or the back. The keys are matched by their physical
position, so they work on layouts where the brackets need AltGr; the actions are also in the command
palette. Each element moves only within its own parent, and one already at the end stays put without
blocking the others.

The console equivalents are `send_forward()`, `send_backward()`, `send_to_front()` and
`send_to_back()` on an element or a collection, the `index` property, and `scene.add(element, index)`
to move an element to the top level.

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

- **Tabs:** the panel's properties are in tabs under its header: Text (text and code), Position
  (place, size, relations and transform), Style (fill, stroke, corners, heads and text styling),
  Layout (groups, rows and columns), Image and Lifetime. Only the tabs that apply show, the open tab
  stays as you select other elements, and a text or code element opens on its Text tab.
- **Values:** type and press Enter, or Escape to keep the old value. Up and Down step a number
  (Shift for ten steps), and dragging a field's label sideways changes it live; either way the
  change is one undo step. A value that is not valid is refused under the field with the
  console's message.
- **Sizes:** a width or height has a unit menu: pixels, `fill`, or a fraction of the parent with
  an offset. Typing `fill` or `rel(0.5, -40)` works too.
- **Keyframes:** a filled ◆ means the playhead is on a keyframe, and an edit changes that key; a
  hollow ◆ means it is between keyframes, and an edit shifts the whole track (the hint says by how
  much). With record on, an edit makes a key. Click ◆ for the next keyframe; right-click it to hold the
  previous keyframe's value at the playhead, or to clear the track.
- **Relations:** a position placed by a relation shows `ƒ box.right + (40, 0)`. Click it to change
  the anchor, the offset, or what it refers to (Pick, then click an element, a tag or a code line;
  the element stays where it is and the offset is recomputed), to type the expression, or to bake
  it into a fixed position. A fixed position's
  "→ make relative" starts a relation that keeps the element where it is: the popover opens already
  picking, so click a target on the canvas or in the tree (an empty part of the slide picks the
  slide), and the popover stays open for the anchor and offset. While picking, the Pick button
  reads Cancel; Escape also stops picking.
- **Relations on the canvas:** a selected element's relation is drawn as a dashed line from the
  point it refers to, to its own anchor, with a dashed outline on what it refers to and the
  expression beside it. Elements that follow the selection show their lines fainter. While a drag
  stretches a relation, its line turns accent and its dashes flow toward the point it refers to.
- **Aligning:** the **In slide** section (**In group1** inside a group) aligns the element by
  fractions with `align_to`: click a dot or type `fx` and `fy`. **to** is the parent unless you
  Pick another target; × goes back to the parent. Inside a group without a fixed size, give the
  group a size or pick another target. In a row or column it sets the alignment across the
  direction.
- **Lifetime:** when the element is born and dies, and its fades, with Born here + fade, Born here,
  Dies here and Always.
- **Several elements:** align and distribute buttons, center on slide, and the properties they
  share ("mixed" when they differ). Buttons that cannot work, such as aligning a child of a column,
  say why.
- **Groups:** direction (none, row, column), size, padding, alignment, gap and Stagger births, in
  the Layout tab. Select and reorder children in the element tree. A child of a row or column
  chooses how it lines up across, in its Position tab.

The console members the panel uses are the same ones you type. For example, the offset field of
a relation runs:

```ff2
box = Rect(x=160, y=200, w=420, h=260, name="box")
label = Text("Hello")
label.left = box.right + (40, 0)
label.offset = (60, 0)
```

## Editing text and code

Select a text or code element and click its source in the Text tab, or double-click the element on
the canvas, or press Enter with it selected. The canvas updates as you type, and the whole edit is
one undo step when you leave the editor. Ctrl+T or Alt+T wraps the selected words in a
tag (browsers keep Ctrl+T for themselves in an ordinary window).

## Undo

Undo (Ctrl+Z) and redo (Ctrl+Shift+Z) are linear, and cover mouse edits, console commands and
changes made on disk, such as a `git checkout`, alike. Image files are outside the document: undo
never changes them.

## Problems

The warning count in the top bar lists what needs attention, such as an image file that is
missing or broken. The slide keeps the last good version of an image until the file is fixed.

See [Keyboard shortcuts](../shortcuts.md) for every key.
