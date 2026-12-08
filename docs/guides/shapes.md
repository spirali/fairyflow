---
icon: lucide/shapes
---

# Shapes

**Reference:** [`Rect()`](../reference/constructors.md#fairyflow.Rect), [`Ellipse()`](../reference/constructors.md#fairyflow.Ellipse), [`Line()`](../reference/constructors.md#fairyflow.Line)

Rectangles, ellipses and lines. A line is a [path](paths-arrows.md) with two nodes. Colors are CSS colors (`"red"`, `"#6c5fd0"`, `"#d99a0680"` with
alpha), and sizes are slide pixels on the 1920×1080 slide.

## Rectangles and ellipses

!!! console

    ```fairyflow
    Rect(x=160, y=200, w=420, h=260)
    Rect(x=660, y=200, w=420, h=260, fill="#d99a06", corner_radius=40)
    r = Rect(x=1160, y=200, w=420, h=260, stroke="#d99a06", stroke_width=8)
    r.fill = None
    Ellipse(x=160, y=600, w=420, h=260, fill="#d94452")
    Ellipse(x=660, y=600, w=260, h=260, fill="#1f9aab", stroke="#1f2330", stroke_width=6)
    ```

!!! editor

    Pick the **Rectangle** (R) or **Ellipse** (E) tool and drag a box on the canvas, or click for a
    200×100 shape; Shift makes a square or a circle. Then change its position, size and look in the
    Properties panel: **Position** for `x`, `y`, `w` and `h`, **Style** for the fill, outline and
    corner radius.

`x` and `y` are the top left corner. A rectangle or an ellipse with `fill = None` has no fill, only
its outline. Fills, outlines and corner radii you do not give come from the shape's
[style](styles.md): the built-in `shape` style unless you name another with `style=`.

Any color can also be a [color constant](project-files.md#constants) by name, such as
`fill="accent"`. The shape then follows that color when its value changes in `project.toml`.

## Gradients

A fill can also be a linear gradient: colors at positions from 0 to 1 along a line, turned by an
angle. Two stops at one position make a sharp edge.

!!! console

    `gradient()` takes colors spread evenly from one side to the other, or `(position, color)`
    pairs:

    ```fairyflow
    Rect(x=160, y=200, w=760, h=300, fill=gradient("tomato", "gold", angle=90))
    Rect(x=1000, y=200, w=760, h=300, fill=gradient((0, "black"), (0.3, "black"), (0.3, "#d99a06"), (1, "#d99a06"), angle=90))
    Ellipse(x=160, y=600, w=760, h=300, fill=gradient("navy", "teal", "#a8e6ef"))
    ```

    Reading a gradient fill gives a `Gradient`, which prints as the call that makes it; its
    `.stops` are `(position, color)` pairs and its `.angle` the degrees.

!!! editor

    On the Style tab of the properties panel, the fill row's mode picker switches between none,
    solid and gradient. A gradient shows a preview bar, its angle and its stops, which you can
    change, add and remove; each change is one undo step.

    ```fairyflow-shot crop="properties" show_code="false"
    Rect(x=160, y=200, w=760, h=300, fill="tomato").select()
    --- gui
    click tab "Style"
    select combobox "fill mode" gradient
    mark tab "Style" 1 "Open the Style tab"
    mark combobox "fill mode" 2 "Switch the fill to gradient"
    mark testid:field-fill_angle 3 "Angle in degrees"
    mark testid:gradient-stop-2 4 "A stop: its color and position"
    mark button "Add stop" 5 "Add a stop"
    ```

`angle` is in degrees, as in CSS: `0` (the default) runs from bottom to top, and angles turn
clockwise, so `90` runs from left to right and `180` from top to bottom. The gradient spans the
shape's own box, or a path's curve, and turns with the shape when it is rotated. A stop may name a
[color constant](project-files.md#constants) and then follows it.

Gradients are for fills only. Outlines, text, code and backgrounds refuse them with
`expected a color, not a gradient`. [Expressions](expressions.md) give colors, so binding a fill to
an expression makes it solid, and reading a gradient fill in an expression is an error.

## Lines

```fairyflow
Line(x=160, y=300, x2=1700, y2=300, stroke="#1f2330", stroke_width=4)
Line(x=160, y=500, x2=900, y2=900, stroke="#d99a06", stroke_width=12)
```

A line's start is `(x, y)` and its end `(x2, y2)`. Set either afterwards like any property. A line
is a path, so `l.end_head = "triangle"` turns it into an arrow; see [Paths and arrows](paths-arrows.md).

## Dashes and line ends

An outline or a line can be dashed. `dash` is a list of lengths in slide pixels: a dash, a gap, a
dash, and so on, repeated along the outline.

```fairyflow
Rect(x=160, y=200, w=420, h=260, fill="transparent", stroke="#1f2330", stroke_width=4, dash=[12, 6])
Ellipse(x=660, y=200, w=420, h=260, fill="transparent", stroke="#d99a06", stroke_width=4,
        dash=[12, 6, 2, 6])
Line(x=160, y=640, x2=1760, y2=640, stroke="#1f2330", stroke_width=8, dash=[32, 16])
Line(x=160, y=760, x2=1760, y2=760, stroke="#1f9aab", stroke_width=12, dash=[0, 24],
     line_cap="round")
Line(x=160, y=880, x2=1760, y2=880, stroke="#d94452", stroke_width=8, dash=[32, 16, 0, 16],
     line_cap="round")
```

To dash an element that exists:

!!! console

    Set `dash`, `dash_offset` and `line_cap`:

    ```fairyflow
    box = Rect(x=560, y=300, w=800, h=480, fill="transparent", stroke="#1f2330", stroke_width=6)
    box.dash = [40, 20]
    box.dash_offset = 20          # start 20 pixels into the pattern
    box.line_cap = "round"        # round the ends of every dash
    ```

!!! editor

    On the Style tab, the **dash** row has a preset menu (solid, dashed, dotted, dash-dot) next to
    a field for the lengths, such as `12 6 2 6`. A preset's lengths follow the stroke width at the
    time you choose it; dotted and dash-dot also set round ends.

    ```fairyflow-shot crop="properties" show_code="false"
    Rect(x=560, y=300, w=800, h=480, fill="transparent", stroke="#1f2330", stroke_width=6).select()
    --- gui
    click tab "Style"
    select combobox "dash preset" dashed
    mark combobox "dash preset" 1 "Pick a preset"
    mark testid:field-dash 2 "or type the lengths"
    ```

- `[]` or `None` is solid. An odd number of lengths repeats twice, so `[10, 4, 2]` draws
  `10 4 2 10 4 2`. A pattern that repeats within less than 1 pixel is drawn solid; the numbers you
  gave are kept.
- A pattern starts at the left end of a rectangle's top edge (after a rounded corner) and runs
  clockwise, and at an ellipse's rightmost point, clockwise. On a path it starts at the first node.
  The last dash is cut where a closed outline meets its start. A positive `dash_offset` moves the
  pattern back along that direction.
- `line_cap` is `"flat"` (the default), `"round"` or `"square"`. It shapes both ends of every dash
  and the two ends of an open path. Round and square ends reach half the stroke width past each end,
  so dashes look longer and gaps shorter. A length of `0` shows as a dot with round ends, a square
  with square ends and nothing with flat ones.
- Dashes belong to the outline. Setting `stroke` to another color or width keeps them;
  `stroke = None` removes the ones set on the element, and a new stroke takes the dashes of the
  element's [style](styles.md). Setting them needs a stroke.

## Changing shapes

```fairyflow
box = Rect(x=160, y=300, w=400, h=240)
box.w = 900
box.fill = "#1f9aab"
box.corner_radius = 120
box.stroke = ("#1f2330", 6)
box.rotation = 8
```

`stroke` is a `(color, width)` pair, or `None` for no outline; `stroke_color` and `stroke_width`
set one of the two and leave the other to the [style](styles.md). `fill`, `stroke_color`,
`stroke_width`, `rotation`, `opacity` and `scale` can be animated, and so can the size `w` and
`h` of a rectangle, ellipse, image, group or component; see [Animation](animation.md).

## Many at once

A loop makes plain elements. To change the result, undo and run it again:

```fairyflow
for i in range(8):
    Ellipse(x=160 + i * 200, y=440, w=160, h=160, fill=f"hsl({i * 40}, 70%, 65%)")
```

See [Layout commands](layout.md) for aligning, distributing and arranging in grids.
