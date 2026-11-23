---
icon: lucide/shapes
---

# Shapes

Rectangles, ellipses and lines. A line is a [path](paths-arrows.md) with two nodes. Colors are CSS colors (`"red"`, `"#968ae0"`, `"#f5c54280"` with
alpha), and sizes are slide pixels on the 1920×1080 slide.

## Rectangles and ellipses

```ff2
Rect(x=160, y=200, w=420, h=260)
Rect(x=660, y=200, w=420, h=260, fill="#f5c542", corner_radius=40)
r = Rect(x=1160, y=200, w=420, h=260, stroke="#f5c542", stroke_width=8)
r.fill = None
Ellipse(x=160, y=600, w=420, h=260, fill="#e06c75")
Ellipse(x=660, y=600, w=260, h=260, fill="#56b6c2", stroke="white", stroke_width=6)
```

`x` and `y` are the top left corner. A rectangle or an ellipse with `fill = None` has no fill, only
its outline. Unset fills, strokes and corner radii come from the project
defaults in `project.toml`.

Any color can also be a [project color](project-files.md#colors) by name, such as
`fill="accent"`. The shape then follows that color when its value changes in `project.toml`.

## Lines

```ff2
Line(x=160, y=300, x2=1700, y2=300, stroke="white", stroke_width=4)
Line(x=160, y=500, x2=900, y2=900, stroke="#f5c542", stroke_width=12)
```

A line's start is `(x, y)` and its end `(x2, y2)`. Set either afterwards like any property. A line
is a path, so `l.end_head = "triangle"` turns it into an arrow; see [Paths and arrows](paths-arrows.md).

## Changing shapes

```ff2
box = Rect(x=160, y=300, w=400, h=240)
box.w = 900
box.fill = "#56b6c2"
box.corner_radius = 120
box.stroke = ("white", 6)
box.rotation = 8
```

`stroke` is a `(color, width)` pair, or `None` for no outline. `fill`, `stroke_color`,
`stroke_width`, `rotation`, `opacity` and `scale` can be animated, and so can the size `w` and
`h` of a rectangle, ellipse, image, group or component; see [Animation](animation.md).

## Many at once

A loop makes plain elements. To change the result, undo and run it again:

```ff2
for i in range(8):
    Ellipse(x=160 + i * 200, y=440, w=160, h=160, fill=f"hsl({i * 40}, 70%, 65%)")
```

See [Layout commands](layout.md) for aligning, distributing and arranging in grids.
