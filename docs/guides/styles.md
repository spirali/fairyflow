---
icon: lucide/palette
---

# Styles

A **style** is a named set of appearance properties, kept in `project.toml`. An element names one
style and takes every property it does not set itself from it. Change the style, and every element
using it changes, on every slide.

## Built-in styles

Five styles are built in. An element that names no style uses the one for its kind:

| Style | Used by |
|---|---|
| `shape` | rectangles, ellipses and closed paths |
| `line` | lines and open paths |
| `arrow` | arrows (the Arrow tool and `Arrow()`); it has an end head |
| `text` | text |
| `code` | code |

Whether a path is an arrow is decided when it is made, and stays so whatever style it gets later.

A new project holds all five with the values of its theme. They are ordinary styles: edit them to
change how new and existing elements look. They cannot be renamed or deleted; if you remove one
from `project.toml` by hand, the editor's built-in values are used and Problems says so.

```fairyflow
Text("Every text without a style", x=160, y=200)
project.styles.text.size = 80
project.styles.shape.corner_radius = 40
Rect(x=160, y=400, w=420, h=260)
```

A style's fill can be a gradient, and every element that follows the style gets it. An element's
own fill still wins:

```fairyflow
project.styles.shape.fill = gradient("navy", "teal", angle=135)
Rect(x=160, y=200, w=420, h=260)
Rect(x=660, y=200, w=420, h=260, fill="#d94452")
```

## Making a style

Set up one element the way you want it, then make a style of it.

!!! console

    ```fairyflow
    first = Line(x=160, y=300, x2=900, y2=300, stroke="#2fa865", stroke_width=8)
    project.styles.from_element(first, "connector")
    Line(x=160, y=500, x2=900, y2=500, style="connector")
    Line(x=160, y=700, x2=900, y2=700, style="connector")
    ```

!!! editor

    Select the element, and on the Style tab choose **New style from selection…** and give the
    style a name.

    ```fairyflow-shot crop="properties" show_code="false"
    Line(x=160, y=300, x2=900, y2=300, stroke="#2fa865", stroke_width=8).select()
    --- gui
    click tab "Style"
    mark button "New style from selection…" 1 "Make a style of this element"
    ```

The new style holds what was set on the element, and the element now uses it and looks the same.
Its `base` is the element's earlier style, if that was not the built-in one.

You can also write a style out:

```fairyflow
project.styles.new("card", base="shape", fill="#e6e3f3", stroke_color="#6c5fd0", stroke_width=3)
Rect(x=160, y=300, w=600, h=360, style="card")
```

Every constructor of a shape, path, text or code takes `style=`. A value you give beside it, such
as `stroke_width=12`, is set on that element and wins over the style.

## Tool styles

With a creation tool active and nothing selected, a chip beside the tools shows the style that the
tool gives new elements. Click it to pick another, such as `connector` for the line tool: every
line you draw then uses it. Each tool keeps its own choice. The choice is not saved, so it starts
again from the built-in style when the editor opens.

## An element's style

The **Style** tab of the Properties panel starts with the element's style, and every appearance row
tells where its value comes from:

- a **dimmed** value is inherited; point at it to see from which style, or that it is the
  editor's built-in value;
- a normal value is set on the element.

Editing an inherited value sets it on that element only. **Reset to style** in a row's menu takes
it from the style again, and **Reset all to style** does that for every property. Picking another
style keeps what is set on the element. With several elements selected, the Style field shows
`mixed` when they differ, and picking a style gives it to all of them.

```fairyflow
project.styles.new("hot", stroke_color="#d94452", stroke_width=10)
a = Line(x=160, y=300, x2=900, y2=300, stroke_width=24)
a.style = "hot"
b = Line(x=160, y=500, x2=900, y2=500, style="hot")
```

```python
a.overrides             # {"stroke_width": 24}
a.inherit("stroke_width")
a.inherit()             # everything from the style
a.style = None          # back to the built-in style
```

An element's style is the same for its whole life: it cannot be keyframed. To change how an
element looks in a later segment, [key its properties](animation.md). A keyed or bound property
takes its value from the keys or the expression, not from the style.

## Changing a style

Change a style in one of three places:

- the **Styles** window: open it with the palette button in the top bar, beside the prologue
  button, pick a style, and edit its fields. A field's menu has **Clear**, which lets it be inherited again;
- the console: `project.styles.connector.stroke_width = 3`;
- `project.toml`, in the editor or any other.

Every element using the style changes, in one undo step.

If you have adjusted an element and want its style to follow, choose
**Update style "connector"** in the Style tab, or `project.styles.connector.update_from(el)`: what
is set on the element moves into the style.

## Basing a style on another

A style can name one other style as its `base`, and takes from it every property it does not set:

```fairyflow
project.styles.new("connector", stroke_color="#2fa865", stroke_width=8)
project.styles.new("optional", base="connector", dash=[24, 12])
Line(x=160, y=300, x2=1700, y2=300, style="connector")
Line(x=160, y=500, x2=1700, y2=500, style="optional")
project.styles.connector.stroke_width = 16
```

A property comes, in order, from: its keys or expression; the element; its style; the style's
`base`, and that style's `base`, and so on; the built-in style of the element's kind; the editor's
built-in value. So an arrow given a style without a `base` still gets its head from `arrow`.

Built-in styles can be a base but have none. A `base` that would form a cycle is refused; one in a
hand-edited file is reported, and the chain stops before a style repeats.

## Renaming and deleting

Rename and delete from a style's row menu in the Styles window, or:

```python
project.styles.connector.rename("link")   # elements and styles based on it follow
del project.styles.link                   # or project.styles.link.delete()
```

Deleting a style changes nothing on screen: each element that used it gets its values set on
itself and moves to its built-in style, and each style based on it takes its values and its
`base`. Removing a style from `project.toml` by hand does the same, and a message says how many
elements kept the look. One undo brings the style back. Renaming a table by hand counts as
removing one style and adding another.

## What a style can set

| Property | Applies to |
|---|---|
| `fill` | shapes and paths: a color or a [`gradient()`](shapes.md#gradients); `"none"` is no fill |
| `stroke_color`, `stroke_width` | shapes, paths and lines; width 0 is no outline |
| `dash`, `dash_offset`, `line_cap` | outlines and lines |
| `corner_radius` | rectangles |
| `start_head`, `start_head_size`, `end_head`, `end_head_size` | open paths |
| `font`, `size`, `weight`, `italic`, `color` | text and code |
| `theme` | code |

A property that an element's kind lacks is ignored, so one style can serve several kinds.
Colors may name a [color constant](project-files.md#constants), numbers a number constant, and
`dash` a dash constant. `font` and `theme` are always taken as written; share a font through a
generic family in [`[fonts]`](project-files.md#fonts).

In `project.toml`:

```toml
[styles.connector]
stroke_color = "accent"      # a color constant
stroke_width = "thick"       # a number constant

[styles.optional]
base = "connector"
dash = [12, 6]
```
