---
icon: lucide/align-horizontal-distribute-center
---

# Layout commands

One-shot commands that arrange elements once and write ordinary positions. To change the result,
move things or run the command again. For layouts that keep themselves up to date, see
[Groups, rows and columns](groups.md) and [Expressions](expressions.md).

## Align and distribute

Aligning lines elements up by `left`, `center` or `right` horizontally, or `top`, `middle` or
`bottom` vertically. Distributing spaces them evenly between the outer two.

!!! console

    ```fairyflow
    boxes = [Rect(x=200 + i * 420, y=200 + i * 90, w=300, h=160 + i * 40) for i in range(4)]
    scene.pick("rect1", "rect2", "rect3", "rect4").align("top")
    ```

    ```fairyflow
    for x, w in ((200, 120), (380, 300), (900, 160), (1500, 220)):
        Rect(x=x, y=420, w=w, h=200)
    scene.elements.distribute_h()
    ```

    `align(edge)` works on any collection, such as `sel.align("left")`. `distribute_h()` spaces
    elements evenly, `distribute_h(gap=40)` uses a fixed gap instead, and `distribute_v()` does
    the same vertically.

!!! editor

    Select two or more elements. The top of the Properties panel shows a strip with a button for
    each edge to align to, and buttons to distribute horizontally and vertically.

    ```fairyflow-shot crop="properties" show_code="false"
    for i in range(4):
        Rect(x=200 + i * 420, y=200 + i * 90, w=300, h=160 + i * 40)
    scene.elements.select()
    --- gui
    mark button "align top" 1 "Align, here by the top edges"
    mark button "distribute horizontally" 2 "Distribute"
    ```

## Center on the slide

```fairyflow
title = Text("Centered", size=96, weight="bold")
title.center_on_slide()
```

`center_on_slide(keep=True)` binds the element to `slide.center` instead, so it
stays centered when its content changes. For other positions, such as the right third of the
slide, use [`align_to()`](expressions.md): `title.align_to(x=0.75)`.

## Stretch across a row or column

A child of a row or column can take the whole room across it.

!!! console

    Set the size across to `"fill"`:

    ```fairyflow
    row = Row(Rect(w=100, h=40), Rect(w=100, h=10), gap=10)
    row.children[1].h = "fill"
    ```

!!! editor

    Select the child, and in the Properties panel choose **stretch** next to *across*.

In a row or column without a size across, a stretched child is as tall (or wide) as its tallest
(widest) sibling that is not stretched too, so the run does not depend on itself. With a size
across (`h=100` on a row), the stretched child gets that size less the padding, and the run's own
length is still measured from its children. `fill` along the run (`w = "fill"` in a row) is the
whole room of the run, not what is left over after the other children. Choosing another alignment
keeps the size the child has.

## Grids

A grid either copies one element into rows and columns, or arranges existing elements, in reading
order. Both write plain positions. A persistent grid box that re-lays itself is planned after the
MVP.

!!! console

    `grid()` copies a template into a grid:

    ```fairyflow
    grid(Rect(w=200, h=200, corner_radius=20), cols=6, rows=3, gap=40, at=(160, 120))
    ```

    `arrange_grid()` arranges existing elements into a grid:

    ```fairyflow
    for i in range(7):
        Ellipse(x=100 + i * 37, y=60 + (i % 3) * 300, w=180, h=180, fill="#1f9aab")
    scene.elements.arrange_grid(cols=4, gap=50, at=(300, 220))
    ```

    `grid()` also arranges a collection in place: `grid(scene.pick("a", "b", "c", "d"), 2, 2, gap=(30, 20))`.
    Rows grow when there are more elements than cells, `cell=(w, h)` sets the cell size, `order="columns"`
    fills down the columns first, `by="id"` orders by ID instead of position, and `group=True` puts the
    result in a new group named `grid1`.

!!! editor

    **Arrange in grid…** (in the multi-selection strip, the Ctrl+G menu or Commands) opens a
    popover with these fields. The canvas previews the result as you change them, and the ✛ moves
    the grid's origin; nothing changes until Apply, which runs `grid(…)` as one undo step. With one
    element selected it makes copies.

    ```fairyflow-shot crop="canvas" show_code="false"
    for i in range(7):
        Ellipse(x=100 + i * 37, y=60 + (i % 3) * 300, w=180, h=180, fill="#1f9aab")
    scene.elements.select()
    --- gui
    click button "Arrange in grid…"
    mark testid:grid-popover 1 "Columns, rows, gap; the canvas previews it"
    ```

## Rows and columns on the canvas

Selecting a row or column, or something inside one, shows its dashed outline and a label such as
`column1 ↓ · gap 24`. The tinted bars between children change the gap for all of them when dragged.
Children that are not alive yet, while the row or column reserves their room, show as dashed slots
labelled with the segment they are born in. **+ item** adds a child like the last one, born one
segment after it (adding a cue if needed); for text and code it opens the editor first. It runs
`column1.add_item(…)`. An empty row or column has no **+ item**, since there is nothing to copy.


- **Create inside:** with a row or column, or one of its children, selected, the Rect, Ellipse, Image, Text and Code tools
  make their element as a child when you click or drag inside its outline (or its dashed box when
  empty). The click only chooses the place among the children, the nearest insertion line. It runs
  `column1.add(Rect(w=…, h=…), 1)`. Outside the outline, or with anything else selected, the
  element goes on the slide as before.
  **New drawing** has no click, so it goes at the end of the selected row or column, or right after
  the selected child (`column1.add(Drawing(…), 1)`).

- **Drop in:** drag an element over a row or column and drop it at the insertion line
  (`column1.add(rect4, 1)`). Hold Shift during the drag to drop it on top instead.
- **Reorder and take out:** select a child (from the element tree), then drag it within the row or
  column to reorder it (`move_child`), or out of it to take it out where you drop it
  (`column1.remove(rect2)`).
- **Wrap:** select two or more elements and choose **Wrap in column** or **Wrap in row** from
  the Ctrl+G menu: `Column(text2, text1, text3, gap=24)`, ordered by position and keeping their
  spacing. The new column is made in the elements' parent (inside a row or column it takes the
  first one's slot); elements from different parents are taken out into a new column on the
  slide.

## Toolbar buttons

The toolbar has **Group**, **Column** and **Row** buttons after the tools. With elements selected,
they wrap the selection (`Group(…)`, `Column(…)`, `Row(…)`); a single element is enough. With
nothing selected, **Column** and **Row** add an empty one at the center of the slide
(`Column()`), and **Group** is disabled.

An empty row or column has no size, so the editor shows a dashed 160×90 box labelled `column` or
`row` in its place. You can click it, select it with a rectangle and use **+ item** on it. The box
disappears as soon as it holds something, and it is never shown in the present window, thumbnails or
exports.

Joining a row or column, or being placed by a grid, removes an expression on the element's position;
a notice offers Undo.

## Stagger births

Staggering makes elements appear one per segment.

!!! console

    ```python
    sel.stagger_births(cues=True)              # one per segment, adding cues if needed
    bullets.children.stagger_births(start=2, fade=0.3)
    ```

    `fade` adds a fade-in like `fade_in`.

!!! editor

    **Stagger births…** (multi-selection strip, a row's or column's children list, or Commands)
    opens a popover. The canvas shows each element's birth segment as a badge before you apply.
    With too few segments, Apply stays off until **add cues if missing** is on.
