---
icon: lucide/layers
---

# Groups, rows and columns

**Reference:** [`Group()`](../reference/constructors.md#fairyflow.Group), [`Row()`](../reference/constructors.md#fairyflow.Row), [`Column()`](../reference/constructors.md#fairyflow.Column)

A group is the one container: it holds elements so they move, scale, rotate and fade together. A
group can also lay its children out in a **row** or a **column**, have a fixed size and padding,
and place its content by alignment.

## Groups

A group's box is the box around its children, and it can be read in expressions like any element.
Grouping elements that already have places moves none of them, and ungrouping leaves the children
where they are.

!!! console

    ```fairyflow
    a = Rect(x=300, y=360, w=240, h=240)
    b = Ellipse(x=600, y=360, w=240, h=240, fill="#d99a06")
    pair = Group(a, b, name="pair")
    pair.rotation = -10
    pair.scale = 1.2
    pair.opacity = 0.7
    ```

    `Group(...)` takes elements and collections, `sel.group()` groups the selection, and
    `ungroup()` dissolves a group.

!!! editor

    Select the elements and press **Group** in the toolbar, or choose it from the group menu
    (Ctrl+G). On the canvas, clicking a child selects the outermost group; pick a child in the
    element tree to reach it.

    ```fairyflow-shot crop="auto" show_code="false"
    a = Rect(x=300, y=360, w=240, h=240)
    b = Ellipse(x=600, y=360, w=240, h=240, fill="#d99a06")
    scene.elements.select()
    --- gui
    mark testid:layout-button-group 1 "Group the selection"
    ```

For children that a Python function builds, see
[Programmable components](components.md).

## Rows and columns

`Column(...)` and `Row(...)` lay their children out in order, so adding a bullet point just works.
They are groups with a `direction`; `Col(...)` is short for `Column(...)`. Like everything created
without a position, they are centered on the slide:

```fairyflow
Column(Text("Hello", size=72), Text("World", size=72), gap=20)
```

```fairyflow
items = [Text(f"Point {n}", size=52) for n in (1, 2, 3)]
bullets = Column(*items, gap=30, x=200, y=240, align="start", name="bullets")
bullets.add(Text("A late addition", size=52, color="#d99a06"), index=1)
```

| Member | Meaning |
|---|---|
| `direction` | `column` (top to bottom), `row` (left to right) or `None` for a free group |
| `align` | Where content goes, as fractions `(fx, fy)`; also `start`, `center` or `end` |
| `gap` | Space between children of a row or column, in slide pixels |
| `reserve` | Keep room for children outside their lifetime (on by default) |
| `add(element, index=None)` | Add a child at the end or at a position |
| `move_child(element, index)` | Reorder a child |

```fairyflow
Row(*[Rect(w=160, h=120 + 60 * i) for i in range(4)], align="end", gap=24)
```

Turning `direction` off leaves the children where they are; turning it on lays them out, starting
where they were, and removes expressions on their positions.

## Alignment and automatic placement

An element created without `x` and `y` has no position of its own: its parent places it by the
parent's `align`, centered by default. At the top level the slide is the parent, so `Text("Hello")`
lands in the middle of the slide. `align` is two fractions: 0 is the left or top edge, 0.5 the
center and 1 the right or bottom edge.

In a free group without a fixed size, automatically placed children overlay each other inside the
box around the group's other children, so they share one center:

```fairyflow
Group(Text("BACK", size=120, color="#c9c4e6"), Text("front", size=56))
```

Moving an automatically placed element, on the canvas or with `move()`, gives it a position of its
own where it ends up.

## Sized boxes and padding

With `w` and `h`, a group has a box of its own size, which does not depend on its children. Content
is aligned inside it, `padding` slide pixels in from the edges, and stays there when the box moves
or resizes:

```fairyflow
card = Group(Rect(w="fill", h="fill", fill="#e6e3f3"),
             Group(Text("Top left", size=56), w="fill", h="fill", padding=40,
                   align=(0, 0)),
             w=900, h=500)
```

`child.align_to(x=1, y=0)` without a target aligns a child inside its sized parent, and in a row or
column it sets only the alignment across the direction. A child cannot be aligned to its own group
when the group has no fixed size, because that group is made from its children; give it `w` and
`h` first.

A group's `w`, `h` and `align` can be animated with `key()`, for example to grow a panel and slide
its content to one side, as can the size of rectangles, ellipses, images and components. `padding`
cannot. Keying an automatic size first fixes it where it is shown, in the same undo step.

## Zooming

A group with a fixed size can magnify its children inside its box with `zoom` and `focus`, and
cut them at its edges. See [Zoom](zoom.md).

## Relative sizes

Rectangles, ellipses, images and groups can be sized relative to the usable area of their parent,
its box without padding: `rel(0.5)` is half of it, `rel(1, -40)` all of it but 40 pixels, and
`"fill"` all of it. At the top level they are relative to the slide.

```fairyflow
panel = Group(Rect(w=rel(1), h=80, fill="#e0a050"),
              Rect(w=rel(0.5), h=80, fill="#50a0e0"),
              w=1200, h=400, padding=40)
```

In a group without a fixed size, a child sized by `"fill"` or `rel()` would depend on a size that
is made from its children, so the command fails with a cycle error. Give the group a size, or
size the background from the content: `bg.w = label.ref.w + 48`. Relative sizes leave the padding
out, so put the padding on an inner group:

```fairyflow
Group(Rect(w="fill", h="fill", fill="#e6e3f3"),
      Group(Text("A label with padding", size=56), padding=24),
      w=800, h=200)
```

A relative width in a row (or height in a column) needs the row to have a fixed width, since a row
is measured by adding its children up.

## Revealing items without shifting

With `reserve` on, a row or column keeps room for every child that exists at any time in the scene,
so revealing items one by one never moves the ones already shown:

```fairyflow show="cues"
items = [Text(f"Step {n}", size=52) for n in (1, 2, 3)]
steps = Column(*items, gap=30)
steps.children.stagger_births(start=1, cues=True)
```

Set `reserve = False` and the row or column reflows to the children that are alive.

!!! todo "Grids and reflow animation"
    A persistent grid box, and animating a row's or column's reflow, come after the MVP. For grids
    now, use the one-shot commands in [Layout commands](layout.md).
