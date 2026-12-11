---
icon: lucide/layout-dashboard
---

# The editor

```bash
fairyflow open my_talk
```

opens the editor in a browser window, served by the `fairyflow` process. Stop it with Q or Ctrl+C in
the terminal (see [what the terminal shows](../getstarted.md#open-a-project)). Closing the window
leaves it running, and running the command again reopens the window. A project opened in a second
window takes over, and the first window says so.

```fairyflow-shot show_code="false"
Text("The editor", size=88, weight="bold", x=160, y=140)
box = Rect(x=160, y=420, w=420, h=260, corner_radius=20, name="box")
Ellipse(x=700, y=420, w=260, h=260, fill="#d99a06")
cue()
box.select()
```

## Areas

| Area | What it holds |
|---|---|
| Scenes | The project's scenes in order. Drag to reorder; add, duplicate, rename and delete. |
| Elements | The current scene's element tree with colors, names and IDs. Selection follows the canvas. See [The element tree](#the-element-tree). |
| Canvas | The slide at the playhead. Select, drag and draw here. The **As played / Flat 1×** toggle (or Z) shows zoom groups and the slide camera unzoomed, with their camera as a frame: see [Zoom](zoom.md#flat-view-and-the-camera-frame). |
| Properties | Everything about the selection: values, keyframes, expressions, lifetime and layout. See [The Properties panel](#the-properties-panel). |
| Console | Python commands that edit the document. See [The console](console.md). |
| Segment strip | One thumbnail per segment. Click to jump. Shows the selected element's lifetime. See [The segment strip](#the-segment-strip). |
| Timeline | The keyframes of the current segment. Scrub, play the segment, set its duration, and toggle record mode. |

## The element tree

Each row shows the element's kind, a small square with its colors, and its name, with the ID after
a name you gave it.

- **Rectangles, ellipses and paths:** the square is filled with the element's fill and bordered
  with its stroke color, dashed when the stroke is. It is hollow without a fill, and has a faint
  outline without a stroke.
- **Text and code:** the square has the element's color. Colors of markup spans and of code
  highlighting are not shown.
- **Images:** a thumbnail of the file takes the square's place. It changes when the file does. A
  file that is missing or cannot be read shows a warning mark instead.
- **Groups, rows, columns and components:** no square.

The colors are those at the playhead, animated and computed ones included; during playback they
change when it stops. Point at a square to read its values, such as
`fill #3fa34d · stroke #222222 2px dashed 12 6`. Rows of elements that are not alive at the playhead are
dimmed.

## The slide

The button at the top of the element tree, with the scene's name, selects the slide itself. The
Properties panel then shows its two tabs: **Camera**, the zoom and focus of the slide's camera (see
[Zoom](zoom.md#zooming-the-whole-slide)), and **Variables**, the slide's variables, which opens
first. Selecting an element, pressing Esc or clicking on empty canvas selects the slide no more.
With nothing selected the panel shows a hint with a **Select slide** link.

## The segment strip

Click a thumbnail to jump to its segment. With one element selected, a bar under the thumbnails
shows the segments it is alive in. Point at the bar to read when the element is born and dies and
how long it fades; a tapered end means it fades there. A small arrow at an end of the strip means
the lifetime goes on past the thumbnails in view.

Drag either end of the bar onto another segment to change when the element is born or dies. Holding
the end at the edge of the strip scrolls the thumbnails. The change is one undo step, echoed as a
console command such as `rect1.dies = 6`. An element inside a component has no handles. Fades, and
exact choices of segments, are in the **Lifetime** tab of the Properties panel.

## Tools

| Tool | Key | What it does |
|---|---|---|
| Select | V | Selects and drags. A selected line, arrow or open path shows a handle at each end. |
| Node tool | N | Shows a path's nodes and handles at a click; drags move one node or handle, and a drag on a segment bends it. |
| Rectangle, ellipse | R, E | Drag a box, or click for a 200×100 shape. Shift makes a square or a circle. |
| Line | L | Drag from start to end, or click for a 200-unit line. Shift snaps to 45°. |
| Arrow, path | A, P | Draw arrows and Bézier paths. Lines, arrows and pen paths are all paths; see [Paths and arrows](paths-arrows.md). |
| Text, code | T, C | Click (or drag a box) and type: the element appears as you type and is kept when you leave the editor. Leaving with nothing typed leaves nothing. Clicking a text with the text tool edits it. |
| Math | M | Click and type Typst math: the formula appears as you type and is kept when you leave the editor. Leaving with nothing typed leaves nothing. Clicking a formula with the math tool edits it. See [Math](math.md). |
| Image | I | Opens the image dialog: pick a file from `assets/`, or type a path to a file elsewhere (linked, not copied). **Place** puts it in the scene at once, at its own size: centered on the slide, or into the selected row or column. |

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

**Styles:** the palette button in the top bar, beside the prologue button, opens the project's
[styles](styles.md) in a window of their own. It lists them, built-in ones first; picking one shows
its properties to edit, its base and chain, and how many elements use it. A style's row menu renames
or deletes it. The rest of the editor stays usable, so changes show as you make them; Escape or the
close button shuts the window.

**Tool styles:** with a creation tool active and nothing selected, a chip beside the tools names
the [style](styles.md) the tool gives new elements; click it to choose another. The choice lasts
until the editor closes, and the tool's command is echoed with `style="…"`.

**Commands (Ctrl+K)** lists the tools and the layout actions by their console names, such as
`grid() · Arrange in grid…`; type to filter and press Enter. **Ctrl+G** opens the group menu at the
selection: Group, Wrap in column, Wrap in row and Arrange in grid….

- **Path ends:** with the select tool, drag the handle at either end of a selected open path and
  release it over an element to attach it. A fixed end released on an empty part of the slide moves
  there. To attach an end to a tag or line of code, see [Paths and arrows](paths-arrows.md).
- **Node tool:** press N, or double-click a path, or press Enter with it selected. Drag nodes and
  handles, or a segment to bend it. S switches the selected nodes between smooth and corner, Delete
  removes them, a double-click on a segment adds a node, and Escape goes back to select.

!!! todo "Still to come"
    Snapping whole elements while dragging is planned.

## Selecting and dragging

- Click to select. Shift+click (or Ctrl+click) adds to the selection.
- Drag from an empty part of the slide to select with a box: everything the box touches is
  selected. Hold Alt to select only what lies completely inside it, and Shift to add to the
  selection. Elements inside a group select the group, as a click does. With something already
  selected, press Alt after the drag has started.
- Hold Alt and drag to move the selection from anywhere on the slide, whatever is under the
  pointer. This reaches an element that is mostly see-through or covered by others: pick it in the
  element tree, then Alt+drag. Rows and columns react to the pointer as in any drag.
- Some Linux desktops use Alt+drag to move windows; GNOME and KDE use the Super key for that by
  default.
- To select by a rule, use the console: `scene.find(lambda e: e.y > 500).select()`.
- Clicking a child of a group selects the outermost group. To reach a child, pick it in the
  element tree.
- Dragging an element whose position is bound changes the number at the end of its expression
  (`box.right + 10` becomes `box.right + 25`), so it still follows its target. A formula with no
  such number is driven and stays put; **Unbind** it to fix it in place.
- Hold Ctrl while dragging to drag copies and leave the originals in place. Releasing Ctrl before the
  mouse makes it an ordinary move again.
- Esc cancels a drag.
- Clicks pass through the transparent parts of images.

## Resizing

Select one rectangle, ellipse, image, group, row or column and eight square handles appear on its
outline. Drag a handle to change the width, the height or both; the opposite side stays where it
is on the slide, also on a rotated element, where the handles follow its sides. The size never
goes below 1 px, and dragging past the opposite side does not flip the element. Esc during the drag
cancels it.

- An image that keeps its proportions (`stretch` off) keeps them on a corner handle; hold Shift to
  change the width and height freely. An image with one automatic size changes only the size that
  is set when you drag a corner.
- A size that is an expression follows it as moving does: `fill` becomes `fill + 20`. A size that
  is a formula cannot take an offset, so the drag changes nothing and says why.
- A group that is sized by its children gets a width and a height of its own. A row's or column's
  child only changes size; the run places it.
- In a segment where a group's size has keys, the drag edits the keys as moving does.

Each drag is one undo step and writes the console commands it stands for, such as
`rect1.w = 150; rect1.move(-20, -30)`.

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

A copy has new IDs for every element, including a group's children. Expressions among the copied
elements follow their copies, and one that reads an element that was not copied is kept in the same
scene. In another scene the name may not exist, and then the property keeps the value it had. A
reference by ID, such as `ids.rect4`, to an element that was not copied becomes `ids.rect0` there,
which no element has, so it never reads an unrelated element. A name is kept only where it is free. Keyframes belong to a
segment: in a scene with fewer segments, lifetimes are clamped to its last segment and keyframes in
segments it lacks are dropped, and the line says how many.

Copying a Krita drawing asks whether the copy gets its own `.kra` file or shares the original's;
sharing means editing one in Krita changes both. The console takes the same answer as
`drawings="copy"` or `drawings="share"`.

From the console, `duplicate()`, `copy()`, `cut()` and `copy_to(scene)` work on one element or a
collection, and `paste()` pastes the clipboard:

```fairyflow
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

```fairyflow-shot show_code="false"
box = Rect(x=160, y=200, w=420, h=260, corner_radius=20, name="box")
label = Text("Hello", size=64)
label.left = box.ref.right + 40
box.select()
```

- **Style:** the Style tab starts with the element's style, and picking another applies it to every
  selected element. **New style from selection…**, **Update style** and **Reset all to style** are
  there too.
- **Inherited values:** a dimmed value comes from the element's style, and pointing at it says
  which style, or that it is built in. Editing it sets it on the element; **Reset to style** in its
  row menu takes it from the style again.
- **Tabs:** the panel's properties are in tabs under its header: Text (text and code), Parameters
  (components), Position (place, size, expressions and transform), Style (fill, stroke, corners,
  heads and text styling), Layout (groups, rows and columns), Image and Lifetime. Only the tabs that
  apply show, the open tab stays as you select other elements, a text or code element opens on its
  Text tab and a component on its Parameters tab.
- **Values:** type and press Enter, or Escape to keep the old value. Up and Down step a number
  (Shift for ten steps); either way the change is one undo step. Opacity also takes a percentage,
  such as `50%`. A value that is not valid is refused under the field with the console's message.
- **Dashes:** an element with a stroke has a **dash** row, with a preset menu and a field for the
  lengths (spaces or commas between them; empty is solid), an **offset** row and an **Ends** row.
  The menu says **custom** when no preset gives exactly those lengths at the stroke's width. See
  [Dashes and line ends](shapes.md#dashes-and-line-ends).
- **Sizes:** a width or height is in slide pixels. Typing `fill`, or `rel(0.5, -40)` for half of
  the parent less 40 pixels, works too.
- **Where a value comes from:** the first column of every row shows one glyph. Nothing means a
  plain value (dimmed when it comes from the style); a filled ◆ means the playhead is on a keyframe, and an edit changes that key; a
  hollow ◆ means it is between keyframes, and an edit shifts the whole track; a teal **=** means
  an expression sets it, and a red **=** that the expression fails and the fallback is shown; **–**
  means the selected elements, or the parts of a combined row such as
  stroke, differ. With record on, an edit makes a key. Click ◆ for the next keyframe.
- **The label menu:** click a row's label to change where its value comes from: **Add keyframe
  here** (the first key, too), **Remove key here**, **Hold previous value here**, **Previous key**,
  **Next key**, **Clear track**, **Set expression…** and **Unbind**. A row set by an expression has
  no key actions. A combined row has a submenu for each part, and with several elements selected
  the menu has the actions that fit all of them. Alt+Enter, or the menu key, in a field opens it.
- **Expressions:** a bound property shows its value, and its expression while you edit it. Type
  `=` to bind a field, with the result shown under it. **Bind to element…** and **Bind x & y to
  element…** in the label menu start picking: click another element (an empty part of the slide
  picks the slide) and the property follows it, with the element staying where it is. Esc cancels
  picking.
- **Bindings on the canvas:** a selected element's bindings are drawn as dashed lines to what it
  reads. Elements that read the selection show their lines fainter.
- **Aligning:** the **Placement · slide** section (**Placement · group1** inside a group) of the
  Position tab aligns the element by fractions with `align_to`: click a dot or type `fx` and `fy`.
  **to** is the parent unless you Pick another target; × goes back to the parent. Inside a group
  without a fixed size, give the group a size or pick another target. In a row or column it sets
  the alignment across the direction.
- **Expand:** the **Expand** button in the Placement section makes a rectangle, ellipse, image or
  group fill its parent, at the parent's top left corner (`expand()`). In a row or column, use
  stretch across instead. For several elements at once, use Expand in the command palette.
- **Lifetime:** when the element is born and dies, and its fades, with Born here + fade, Born here,
  Dies here and Always.
- **Several elements:** align and distribute buttons, center on slide, and the properties they
  share ("mixed" when they differ). Buttons that cannot work, such as aligning a child of a column,
  say why.
- **Groups:** direction (none, row, column), size, padding, alignment, gap and Stagger births, in
  the Layout tab. Select and reorder children in the element tree. A child of a row or column
  chooses how it lines up across, in its Position tab.
- **Zoom:** at the bottom of a group's Layout tab, a folded **Zoom** line such as `Zoom · 2×
  (keyed)` unfolds to **zoom**, **focus** and **Clip to box**. It starts unfolded for a group that
  zooms. See [Zoom](zoom.md).

The console members the panel uses are the same ones you type. For example, typing `=box.right + 40`
in the x field of a label runs:

```fairyflow
box = Rect(x=160, y=200, w=420, h=260, name="box")
label = Text("Hello")
label.left = box.ref.right + 40
```

- **Expressions:** type `=` in a number, length or color field to bind it; a bound row shows its
  value, and its expression while you edit it. **Bind to element…** in the label menu of **x** and
  **y** binds to another element you click. See [Expressions](expressions.md).
- **Variables:** a group's Variables tab (and the selected slide's Variables tab) lists variables and adds, edits, renames and removes them. See
  [Variables](variables.md).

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
missing or broken. The slide keeps the last good version of an image until the file is fixed;
its row in the element tree shows a warning mark meanwhile.

See [Keyboard shortcuts](../shortcuts.md) for every key.
