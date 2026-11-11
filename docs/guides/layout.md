---
icon: lucide/align-horizontal-distribute-center
---

# Layout commands

One-shot commands that arrange elements once and write ordinary positions. To change the result,
move things or run the command again. For layouts that keep themselves up to date, see
[Groups, rows and columns](groups.md) and [Relations](relations.md).

## Align

```ff2
boxes = [Rect(x=200 + i * 420, y=200 + i * 90, w=300, h=160 + i * 40) for i in range(4)]
scene.pick("rect1", "rect2", "rect3", "rect4").align("top")
```

`align(edge)` lines up a collection by `left`, `center` or `right` horizontally, or `top`,
`middle` or `bottom` vertically. In the editor, select elements and run `sel.align("left")`.

## Distribute

```ff2
for x, w in ((200, 120), (380, 300), (900, 160), (1500, 220)):
    Rect(x=x, y=420, w=w, h=200)
scene.elements.distribute_h()
```

`distribute_h()` spaces elements evenly between the outer two, and `distribute_h(gap=40)` uses a
fixed gap instead. `distribute_v()` does the same vertically.

## Center on the slide

```ff2
title = Text("<text size='96' weight='bold'>Centered</text>")
title.center_on_slide()
```

`center_on_slide(keep=True)` places the element by a relation to `slide.center` instead, so it
stays centered when its content changes. For other positions, such as the right third of the
slide, use [`align_to()`](relations.md#aligning-inside-something): `title.align_to(x=0.75)`.

## Grids

`grid()` copies a template into a grid:

```ff2
grid(Rect(w=200, h=200, corner_radius=20), cols=6, rows=3, gap=40, at=(160, 120))
```

`arrange_grid()` arranges existing elements into a grid, in reading order:

```ff2
for i in range(7):
    Ellipse(x=100 + i * 37, y=60 + (i % 3) * 300, w=180, h=180, fill="#56b6c2")
scene.elements.arrange_grid(cols=4, gap=50, at=(300, 220))
```

Both write plain positions. A persistent grid box that re-lays itself is planned after the MVP.
