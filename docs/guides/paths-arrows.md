---
icon: lucide/spline
---

# Paths and arrows

**Reference:** [`Path()`](../reference/constructors.md#constructors-path), [`Arrow()`](../reference/constructors.md#constructors-arrow)

Arrows that point at things are one of the main reasons FairyFlow exists, together with code slides.
An arrow's end can be attached to an element, a tag in text or code, or a code line, so it follows
whatever it points at.

Lines, arrows and Bézier paths are one kind of element, a **path**. `Line()`, `Arrow()` and
`Path()` (and the line, arrow and pen tools) are shortcuts that make one: a line is a path with two
nodes and no heads, an arrow is a path with a head whose end is fixed or attached. Every path has
the same members and is edited the same way, so a line can grow a head and a pen path can point at
something. `element.kind` reads `"path"` for all of them.

## Arrows

```fairyflow
box = Rect(x=1200, y=360, w=420, h=260, fill="#1f9aab")
code1 = Code("def f():\n    «ret:return» 42", "python", x=160, y=420, size=48)
Arrow((0, 0), (10, 10), stroke_width=4, name="note")
note.start = code1.ref.tag("ret").right_center + (12, 0)
note.end = box.ref.center
```

`Arrow(start, end)` takes a point `(x, y)` for each end. To attach an end, assign it an anchor read
from `.ref`, such as `box.ref.left_center`, with any offset added as `+ (dx, dy)`: the end goes
exactly there. `box.ref.edge_toward(point, 8)` instead stops 8 pixels outside the box's outline, on
the side facing `point`; [Expressions](expressions.md#arrows) connects two shapes this way.

Move the box and the arrow follows it:

```fairyflow
box = Rect(x=1200, y=200, w=420, h=260, fill="#1f9aab")
a = Arrow((300, 540), (900, 540), stroke_width=4)
a.end = box.ref.left_center
box.move(0, 400)
```

Assign an anchor to attach an end, and unbind it to detach it:

```fairyflow
box = Rect(x=1200, y=360, w=420, h=260, fill="#1f9aab")
code1 = Code("def f():\n    «ret:return» 42", "python", x=160, y=420, size=48)
a = Arrow((900, 300), (900, 700), stroke_width=4)
a.end = box.ref.bottom_center + (0, 10)      # attached, 10 pixels below the box
a.start = code1.ref.lines(2, 2).left_center  # attached to a line of code
a.unbind("end")                              # detached, and left where it was
a.end = (900, 900)                           # fixed at another point
```

The end is unbound as `"end"` and the start as `"pos"`.

Other elements can be placed relative to an arrow's ends, which are read from `.ref` like anchors:
`label.pos = a.ref.end + (8, 0)`. Every open path has `start` and `end`, and `x2`, `y2` read and
move its end point.

When an end is fixed or attached, the path is *pinned*: its curve stretches and turns between its
start and its end, as an arrow's does. A free path, such as a fresh `Line()` or pen path, moves as
one piece, also when its `start` is attached. Setting `end` pins a free path, leaving its start
where it is, and `a.end = None` unpins it again, keeping its current shape. A pinned path cannot be
closed; unpin it first.

## Heads and curves

```fairyflow
styles = ["none", "triangle", "chevron", "dot"]
for i, style in enumerate(styles):
    y = 300 + i * 180
    Arrow((260, y), (1660, y), start_head=style, end_head=style, head_size=36,
          curve=0.15, stroke_width=4)
```

Each end has a head: `none`, `triangle`, `chevron` or `dot`, with a size in slide pixels that does
not follow the stroke width. Arrows take their look from the built-in `arrow`
[style](styles.md), which puts a triangle at the end; lines and pen paths use `line`, with none.
An arrow stays an arrow whatever style you give it: a style without a `base` still gets what it
does not set from `arrow`. Set heads on any path with `a.end_head = "chevron"` or `a.start_head = ("dot", 30)`. Heads use
the stroke's color, so a path without a stroke shows none, and setting one needs a stroke. Only open paths draw them; a closed path
keeps its heads for when it is opened again. On a short arrow, the heads shrink together to fit.

```fairyflow
l = Line(300, 540, 1600, 540, stroke_width=6)
l.end_head = "triangle"
```

`curve` bends the arrow to the left of its direction by that fraction of its length; a negative
value bends it to the right. The curve keeps its shape relative to the ends, so it stretches and
turns as they move.

## Dashed lines and arrows

```fairyflow
Arrow((260, 360), (1660, 360), stroke_width=6, dash=[24, 12], start_head="dot")
Path([(0, 300), Node(250, 0, out=(140, 0), smooth=True), (500, 300)],
     x=700, y=520, stroke="#d99a06", stroke_width=16, dash=[1, 32], line_cap="round")
```

`dash`, `dash_offset` and `line_cap` work on every path, as on
[shapes](shapes.md#dashes-and-line-ends). Only the body is dashed: heads are always solid. The
pattern is measured from the path's first node, so changing a head does not shift the dashes. A
head covers the path's end, so `line_cap` shows only at ends without one.

## Bézier paths

```fairyflow
Path([(0, 300), Node(250, 0, out=(140, 0), smooth=True), (500, 300)],
     x=200, y=300, stroke="#d99a06", stroke_width=8)
Path([(0, 0), (400, 0), (200, 360)], closed=True, x=1100, y=300, fill="#6c5fd0")
```

`Path(nodes, closed=False, x=0, y=0)` takes points for sharp corners and `Node` values for nodes
with handles. Positions are relative to `(x, y)`. `Node(x, y, in_=…, out=…, smooth=True)` gives
handles as `(dx, dy)` offsets; a smooth node keeps its two handles in line. Only a closed path is
filled.

Every node can be read and changed in slide pixels:

```python
p = Path([(0, 0), (300, 0), (300, 200)], x=400, y=300)
p.nodes[1].move(40, -20)
p.nodes[1].out = (60, 0)
p.nodes[1].smooth = True
p.insert_node(0, t=0.5)     # a new node halfway along the first segment, keeping the shape
p.delete_node(2)
p.closed = True
```

A path keeps at least two nodes. Deleting an end node makes its neighbour the new end, and an
attached end stays attached. On a pinned path, moving the first or last node with `nodes[i].move()`
moves that end alone: the other nodes stay where they are. An attached end does not move this way.

## On the canvas

- **Arrow tool (A):** drag from one point to another. Both ends are fixed points; attach them with
  the select tool or from the console.
- **Line tool (L):** drag from one point to another for a two-node path.
- **Pen tool (P):** click to place sharp corners and click-drag to place smooth nodes. Click the
  first node to close the path, or press Enter or Escape to finish it open.
- **Select tool (V):** a selected open path shows a handle at each end. Release an end over an
  element to attach it: it follows that element and stops 8 pixels outside its outline. A free path
  is pinned first. Drag a fixed end to an empty part of the slide to move it (on a pinned path the
  curve stretches to it). An attached end does not move to an empty part of the slide: unbind it
  first, with `a.unbind("end")` or, for the start, `a.unbind("pos")`. Dragging anywhere else on the
  path moves it.
- **Node tool (N):** click a path and its nodes and handles show at once. Drag a node or handle to
  move only it; drag a segment to bend it. Shift-click or drag a box to select several nodes, press
  **S** to switch them between smooth and corner, **Delete** to remove them, and double-click a
  segment to add a node. Dragging an attached end keeps it attached. Double-click a path or press
  Enter with it selected to switch to the node tool; Escape goes back to select.
- **Arrow to token:** in the code editor, select a token and press **Arrow to token**. The token
  is tagged if it is not already, and a new arrow points at it, as one undo step. From the console
  this is `code1.arrow_to("ret")`.

## Animating a shape

A path's whole shape is one animatable property, `shape`. Every node moves together
between keyframes, with the keyframe's easing:

```fairyflow animate
p = Path([(0, 300), Node(300, 0, out=(160, 0), smooth=True), (600, 300)],
         x=660, y=360, closed=True, fill="#6c5fd0")
cue()
p.key("shape", at=0)
p.key(shape=[(660, 660), (960, 900), (1260, 660)], at=1.5, ease="ease-in-out")
```

`p.key("shape")` keys the current shape at the playhead, and `p.key(shape=[...])` keys a list of
points or Nodes on the slide, with as many nodes as the path has. With record mode on, moving any
node keys the whole shape. Adding or deleting a node changes every keyframe the same way, so no
keyframe's shape changes.

A pinned path's end animates too, as `end_x` and `end_y`; see [Animation](animation.md).

!!! todo "Path morphing"
    Morphing between unrelated paths with different node counts is undecided: later or never.
