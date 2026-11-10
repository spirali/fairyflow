---
icon: lucide/layers
---

# Groups and stacks

## Groups

A group holds elements so they move, scale, rotate and fade together. Its box is the box around its
children, and it can be used in relations like any element.

```ff2
a = Rect(x=300, y=360, w=240, h=240)
b = Ellipse(x=600, y=360, w=240, h=240, fill="#f5c542")
pair = Group(a, b, name="pair")
pair.rotation = -10
pair.scale = 1.2
pair.opacity = 0.7
```

`Group(...)` takes elements and collections, and `sel.group()` groups the selection. `ungroup()`
dissolves a group and leaves its children where they are. On the canvas, clicking a child selects
the outermost group; pick a child in the element tree to reach it.

## Stacks

A stack arranges its children in order along one axis, so adding a bullet point just works:

```ff2
items = [Text(f"<text size='52'>Point {n}</text>") for n in (1, 2, 3)]
bullets = Stack(*items, gap=30, x=200, y=240, name="bullets")
bullets.add(Text("<text size='52' color='#f5c542'>A late addition</text>"), index=1)
```

| Member | Meaning |
|---|---|
| `direction` | `column` (top to bottom, the default) or `row` |
| `align` | `start`, `center` or `end` across the direction |
| `gap` | Space between children, in slide pixels |
| `reserve` | Keep room for children outside their lifetime (on by default) |
| `add(element, index=None)` | Add a child at the end or at a position |
| `move_child(element, index)` | Reorder a child |

```ff2
row = Stack(*[Rect(w=160, h=120 + 60 * i) for i in range(4)], direction="row",
            align="end", gap=24, x=200, y=300)
```

## Revealing items without shifting

With `reserve` on, a stack keeps room for every child that exists at any time in the scene, so
revealing items one by one never moves the ones already shown:

```ff2 show="cues"
items = [Text(f"<text size='52'>Step {n}</text>") for n in (1, 2, 3)]
steps = Stack(*items, gap=30, x=200, y=240, align="center")
steps.children.stagger_births(start=1, cues=True)
```

Set `reserve = False` and the stack reflows to the children that are alive.

!!! todo "Grids and reflow animation"
    A persistent grid box, and animating a stack's reflow, come after the MVP. For grids now, use the
    one-shot commands in [Layout commands](layout.md).
