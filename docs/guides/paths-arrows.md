---
icon: lucide/spline
---

# Paths and arrows

Arrows that point at things are one of the main reasons ff2 exists, together with code slides.
An arrow's end can be attached to an element, a tag in text or code, or a code line, so it follows
whatever it points at.

## Arrows

```ff2
box = Rect(x=1200, y=360, w=420, h=260, fill="#56b6c2")
code1 = Code("def f():\n    «ret:return» 42", "python", x=160, y=420, size=48)
Arrow(code1.tag("ret").right + (12, 0), box.center, stroke_width=4)
```

`Arrow(start, end)` takes a point `(x, y)` or an anchor for each end. An end attached at a
`center` stops just outside its target's outline, 8 pixels short of it. An end attached at an edge
or corner, such as `box.left`, goes exactly there, plus any offset you add with `+ (dx, dy)`.

Move the box and the arrow follows it:

```ff2
box = Rect(x=1200, y=200, w=420, h=260, fill="#56b6c2")
a = Arrow((300, 540), box.center, stroke_width=4)
box.move(0, 400)
```

Assign a point to fix an end, or an anchor to attach it:

```python
a.end = (900, 300)          # fixed at a point
a.end = box.bottom + (0, 10)
a.start = code1.line(2).left
a.end_gap = 20              # stop further from a center-attached target
```

Other elements can be placed relative to an arrow's ends, which are anchors too:
`label.left = a.end + (8, 0)`.

## Heads and curves

```ff2
styles = ["none", "triangle", "chevron", "dot"]
for i, style in enumerate(styles):
    y = 300 + i * 180
    Arrow((260, y), (1660, y), start_head=style, end_head=style, head_size=36,
          curve=0.15, stroke_width=4)
```

Each end has a head: `none`, `triangle`, `chevron` or `dot`, with a size in slide pixels that does
not follow the stroke width. By default only the end has one, a triangle. Set heads with
`a.end_head = "chevron"` or `a.start_head = ("dot", 30)`. On a short arrow, the heads shrink
together to fit.

`curve` bends the arrow to the left of its direction by that fraction of its length; a negative
value bends it to the right. The curve keeps its shape relative to the ends, so it stretches and
turns as they move.

## Bézier paths

```ff2
Path([(0, 300), Node(250, 0, out=(140, 0), smooth=True), (500, 300)],
     x=200, y=300, stroke="#f5c542", stroke_width=8)
Path([(0, 0), (400, 0), (200, 360)], closed=True, x=1100, y=300, fill="#968ae0")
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

A path keeps at least two nodes, and an arrow keeps its first and last nodes, which are its ends.

## On the canvas

- **Arrow tool (A):** drag from one point to another. Hold **Ctrl** to see anchor dots on nearby
  elements and tags, and release on one to attach that end.
- **Dragging an end** of a selected arrow follows the usual rules for relations: a plain drag fixes
  it in place, **Alt**-drag keeps the relation and changes its offset, and **Ctrl**-drag attaches it
  to another anchor.
- **Bending:** drag the small handle in the middle of a selected arrow to curve it. Dragging
  anywhere else on the arrow moves it.
- **Pen tool (P):** click to place sharp corners and click-drag to place smooth nodes. Click the
  first node to close the path, or press Enter or Escape to finish it open.
- **Node editing:** double-click a path or arrow, or press Enter with it selected. Drag nodes and
  handles, Shift-click or drag a box to select several, press **S** to switch the selected nodes
  between smooth and corner, **Delete** to remove them, and double-click a segment to add a node.
  Escape or a click away ends node editing.
- **Arrow to token:** in the code editor, select a token and press **Arrow to token**. The token
  is tagged if it is not already, and a new arrow points at it, as one undo step. From the console
  this is `code1.arrow_to("ret")`.

## Animating a shape

A path's or arrow's whole shape is one animatable property, `shape`. Every node moves together
between keyframes, with the keyframe's easing:

```ff2 animate
p = Path([(0, 300), Node(300, 0, out=(160, 0), smooth=True), (600, 300)],
         x=660, y=360, closed=True, fill="#968ae0")
cue()
p.key("shape", at=0)
p.key(shape=[(660, 660), (960, 900), (1260, 660)], at=1.5, ease="ease-in-out")
```

`p.key("shape")` keys the current shape at the playhead, and `p.key(shape=[...])` keys a list of
points or Nodes on the slide, with as many nodes as the path has. With record mode on, moving any
node keys the whole shape. Adding or deleting a node changes every keyframe the same way, so no
keyframe's shape changes.

An arrow's end offset animates too, as `end_x` and `end_y`; see [Animation](animation.md).

!!! todo "Path morphing"
    Morphing between unrelated paths with different node counts is undecided: later or never.
