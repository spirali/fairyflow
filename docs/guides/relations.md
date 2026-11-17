---
icon: lucide/link
---

# Relations

A relation places an element relative to something else, and keeps it there when the other thing
moves or changes size.

```ff2
box = Rect(x=300, y=360, w=420, h=260, name="box")
label = Text("<text size='48'>label</text>", name="label")
label.left = box.right + (30, 0)
pin = Ellipse(w=40, h=40, fill="#f5c542")
pin.center = box.top_right
```

## Anchors

An anchor is a named point of an element's box:

| Anchor | Point |
|---|---|
| `center` | The middle |
| `left`, `right`, `top`, `bottom` | The middle of that edge |
| `top_left`, `top_right`, `bottom_left`, `bottom_right` | A corner |
| `baseline` | On a tag only: where its letters sit |

Reading an anchor gives a point you can add an offset to: `box.right + (30, 0)`. Assigning an anchor
to an anchor places that point of the element there: `label.left = …` puts the middle of the label's
left edge at the target.

For any other point, `at(fx, fy)` picks one by fractions of the box: `at(0, 0)` is the top left,
`at(0.5, 0.5)` the center and `at(1, 1)` the bottom right. It works on both sides:
`dot.top_left = box.at(0.25, 1)` puts the dot a quarter of the way along the box's bottom edge.

## Aligning inside something

`align_to(x=…, y=…, to=…)` aligns an element inside another one (the slide when `to` is left out)
by fractions: `x=0` lines up the left edges, `x=0.5` centers and `x=1` lines up the right edges;
`y` does the same from top to bottom. It writes a relation, so the element keeps its place when the
target moves or resizes. An axis left out keeps its current distance from the target's edge.

```ff2
card = Rect(400, 250, 1120, 580, fill="#2a2b3d")
title = Text("<text size='64'>Centered on top</text>")
title.align_to(x=0.5, y=0.1, to=card)
tag = Text("<text size='36' color='#f5c542'>bottom right</text>")
tag.align_to(x=0.95, y=0.9, to=card)
```

Without `to`, inside a group with a fixed size (`w` and `h`), `align_to()` aligns the element in
the group's box minus its padding and keeps that alignment as the group changes; in a row or column
it sets only the alignment across the direction (see [Groups, rows and columns](groups.md)). An
element cannot be aligned inside its own group when the group has no fixed size, because that box is
made from its children: give the group a size, or align to a sibling instead.

In the editor, the Position tab's **In slide** (or **In group1**) section does the same: click a
dot of the grid or type `fx` and `fy` to align in the parent, or **Pick** another target on the
canvas or in the tree first.

## What can be referred to

- Another element of the same scene: `label.left = box.right`
- A group's box: `caption.top = pair.bottom + (0, 20)`
- A tag in a text or code element: `note.left = code1.tag("ret").right + (10, 0)`
- Lines of a code element: `note.top = code1.line(3).bottom`
- The slide itself: `title.center = slide.center`

```ff2
code = Code("""x = 1
y = «sum:x + 1»
print(y)""", language="python", x=200, y=300, size=56)
note = Text("<text size='40' color='#f5c542'>evaluated first</text>")
note.left = code.tag("sum").right + (40, 0)
corner = Text("<text size='32' color='#a8a4c8'>slide 3</text>")
corner.bottom_right = slide.bottom_right + (-40, -30)
```

## Changing a related element

- `move(dx, dy)` changes the relation's offset; the element still follows its target.
- Setting `x`, `y` or calling `place(x, y)` replaces the relation with a fixed position.
- Dragging on the canvas keeps the relation and changes only its offset, as `move` does.
- **Bake to absolute** in the relation popover, like setting `x` and `y`, replaces the relation
  with a fixed position where the element is now.

## Cycles and missing targets

Relations form a dependency graph. A command that would create a cycle (`a` follows `b`, which
follows `a`) fails with an error and changes nothing:

```python
a.left = b.right
b.left = a.right
# ValueError: elements depend on each other in a cycle: rect1, rect2
```

When you delete an element that others follow, they stay where they were.

Arrow ends are relations too: `a.end = box.center` attaches an arrow's end, and an end attached at
a `center` stops at the target's outline. An arrow's `start` and `end` are anchors other elements
can follow, such as `label.left = a.end + (8, 0)`. On the canvas, hold Ctrl while dragging an
arrow end to attach it to an anchor. See [Paths and arrows](paths-arrows.md).

!!! todo "Snapping to anchors"
    Creating a relation by snapping a whole element to an anchor while dragging is planned. Arrow
    ends already snap with Ctrl.

!!! todo "Targets outside their lifetime"
    How a relation behaves while its target is outside its lifetime is not final.
