---
icon: lucide/link
---

# Expressions

A property can follow something else. Bind it to an **expression** and it is worked out again
whenever anything it reads changes: another element's position, a size, a variable, the playhead.

```fairyflow
box = Rect(x=300, y=360, w=420, h=260, name="box")
label = Text("label", size=48, name="label")
label.left = box.ref.right + 30
pin = Ellipse(w=40, h=40, fill="#d99a06", name="pin")
pin.pos = box.ref.top_right
pin.origin = "center"
```

## Binding

A property is bound from the console or from the Properties panel, and either way it is the
same expression, stored as text in the document.

!!! console

    Read an element as `.ref` to build an expression. Everything you do to a `.ref` is recorded, not
    calculated, and assigning the result binds the property:

    ```python
    label.y = title.ref.y + 50       # stored as: title.y + 50
    badge.pos = box.ref.top_right + (8, -8)
    ```

    Without `.ref`, `title.y + 50` is a plain number and stores a constant. `expr("title.y + 50")`
    binds from text, and an error is reported with its position before anything changes.
    `el.definition("y")` tells how a property gets its value, and `el.unbind("y")` replaces the
    expression by the value it gives now.

!!! editor

    Type `=` and an expression in a number, length or color field: `=title.bottom + 24`. While you
    type, the field shows what is wrong, or what the expression gives now (`→ 150`). A bound row has a
    teal **=** in its first column and works like a spreadsheet cell: it shows the value, and shows
    `= expression` while you edit it. Typing a plain value replaces the expression.

    Click a row's label to open its menu. **Edit expression**, **Unbind** and **Select source element**
    are there for a bound row, and **Set expression…** for any other number, length or color row. On
    **x** and **y**, **Bind to element…** and **Bind x & y to element…** let you click another element
    on the canvas: the property is bound to the nearest edge or corner of that element, and the element
    stays where it is. Press Esc to cancel.

    With several elements selected, a field bound on any of them shows the shared value, or
    "mixed". Typing an expression into it binds them all.

    ```fairyflow-shot crop="properties" show_code="false"
    box = Rect(x=300, y=200, w=420, h=260, name="box")
    label = Text("label", size=48, x=300, y=600, name="label")
    label.select()
    --- gui
    click tab "Position"
    fill testid:field-y "=box.bottom + 24"
    mark testid:field-y 1 "Type = and an expression"
    ```

Expressions can use `+ - * / %`, comparisons, `and`, `or`, `not`, `if(c, a, b)`, points such as
`(10, 20)`, and functions: `sin`, `cos`, `sqrt`, `min`, `max`, `clamp`, `lerp`, `mix`,
`polar(r, a)`, `rotate`, `distance` and more. They give the same result everywhere, in the editor,
exports and the player. The [expression language reference](../reference/expressions.md) lists every
name, member and function.

## What an expression can read

- Elements by name, and children through their group: `card.title.y`. A bare name is looked up in
  the enclosing groups and then the scene.
- Any element by its ID, wherever it is: `ids.rect3.y`. This is how an expression reads an element
  you have not named, and it keeps working when the element is renamed or moved to another group.
- Members of a box: `x y w h left right top bottom center_x center_y`, and the anchors `center`,
  `top_left`, `top_right`, `bottom_left`, `bottom_right`, `left_center`, `right_center`,
  `top_center`, `bottom_center`. They are in the reader's own coordinates.
- `point(fx, fy)` by fractions of the box, `edge_toward(p, gap)` for where a line toward `p`
  leaves the outline, a tag's or line's box: `code1.tag("ret").right`, `code1.line(3).bottom`.
- Open paths: `start`, `end`, `at(t)` and `tangent(t)` for a point `t` of the way along.
- `slide`, `parent`, `self`, the project's constants and the group variables ([Variables](variables.md)).

The functions (`sin`, `round`, `clamp`, `mix`, `polar`, …) are also in the console as `ff.sin()`
and so on. Given plain numbers, points or colors they compute the value with the same code as
expressions, so a result is the same in both places, and so are the errors: `ff.sqrt(-1)` fails
because the result is not a finite number, and `ff.min(1)` because `min` takes two or more
numbers. `ff.mix("#000000", "#ffffff", 0.5)` mixes colors. Given a reference such as `box.ref.x`
they build an expression instead.

## Sizes: `fill` and `rel`

For `w` and `h`, `fill` is the whole content box of the parent, `rel(0.5)` is a fraction of it and
`fill - 40` an offset. `rect.w = "fill"` and `rect.w = rel(0.5)` work as written.

`fill` asks the parent for one axis only. In a group with that size set, the room is the size
less the padding, and the group is not measured. In a row or column without a size across, the
room across is the extent of the children that do not ask for it, so a child can match its
tallest sibling without a cycle (see [Layout](layout.md)). Along the run, `fill` is still the
whole room, not what is left over.

## Steps and progress

`scene` and `deck` tell an expression where playback is. A step is a segment: what lies between
two cues.

| Expression | Value |
|---|---|
| `scene.step` | the current step of this scene, from 0 |
| `scene.steps` | how many steps this scene has |
| `scene.progress` | 0 to 1 through this scene |
| `deck.scene` | this scene's position in the presentation, from 0 |
| `deck.scenes` | how many scenes there are |
| `deck.step` | the current step counted over all scenes, from 0 |
| `deck.steps` | how many steps the whole presentation has |
| `deck.progress` | 0 to 1 through the whole presentation |

Progress is 0 on the first step and 1 at the end of the last one. A step that only waits for
the next cue moves it by one step at once; a step that animates moves it a little at a time while
it plays, so a bar bound to it grows smoothly. A one-step scene is always at 1. `deck` and
`scene` count the scenes in their order in the project, and a cue added in another scene changes
`deck.steps` here too. A misspelled member (`deck.progres`) is refused when you bind it.

```python
bar.w = expr("deck.progress * slide.w")
label = Text("{deck.scene + 1} / {deck.scenes}")
```

`deck` is a reserved name, like `scene`: no element can be called that. So is `ids`.

## Moving a bound element

Dragging on the canvas and `move()` in the console work the same way. They change the number at the
end of the expression: `title.y + 50` moved down 30 becomes `title.y + 80`; a plain reference such
as `box.right` gets an offset. A property that is a formula (`cx + r * cos(a)`) cannot move that
way, so it stays put, and during a drag the editor says it is driven.

When you move several elements together, one whose expression reads where another of them is
already follows it. Its expression stays as it is, so it moves once.

`place()` and assigning a position are different: they set the position itself.

## Cycles and missing names

A command that would make properties depend on each other fails and changes nothing. A name that
stops resolving (a deleted element) keeps the value the property had, and the panel shows why.
Renaming an element or variable rewrites every expression that names it. Taking an element's name
away (`rect3.name = None`) rewrites them to `ids.rect3`.

## Python functions

To build a whole set of children from parameters instead, see [Programmable components](components.md); expressions read a component's children, `params` and `ports` by name.

An expression can call a Python function you register, with any number of arguments:

```python
import math

@ff.function
def wave(t, n):
    return 300 + 100 * math.sin(n * t)

dot.y = wave(phase.ref.x, 3)          # binds dot.y to wave(phase.x, 3)
label.y = expr("wave(phase, 3)")      # the same, from text
print(wave(1.0, 3))                   # plain values just run it now
```

You can also type `=wave(phase.x, 3)` in a field of the properties panel. A function returns a
number, a pair of numbers, text, a bool or a `#rrggbb` color, and the result must fit the property
it is bound to. A name that is not registered is refused when you bind it.

**Elements as arguments.** `badge.y = badge_y(card.ref)` hands the function a read-only view of
`card`: `card.h`, `card.center`, `card.point(0.5, 1)`, `card.children`, `card.child("title")` and
the other members expressions can read. The function reads only what it needs, so moving `card`
does not call it again when it only looks at `card.h`. A function that reads what the property it
is bound to depends on is a cycle, and the binding is refused.

**Rules.** A function must give the same result for the same inputs and have no side effects: no
random numbers, clock or changing files. The editor remembers results (`ff.function_stats()`
shows calls and hits) and the bake relies on this. A function cannot read or change the document
(`scene`, `sel`, constructors, element properties): pass what it needs as arguments.

**Missing functions.** A project opens without its functions. A binding whose function is not
registered keeps the value it had and the panel says "missing function". Registering the
function again brings it back. Text substitutions (`{...}` in text) cannot call functions.

**Play and export.** Pressing Play, Next, Back or Present runs each function over the whole scene
first ("Preparing…"), then plays from those results, so no Python runs during playback. If a
function fails anywhere in the scene, playback does not start and the problem list says where.

## Arrows

An arrow end is bound like anything else, and `edge_toward` keeps it clear of both outlines:

```fairyflow
box = Rect(x=200, y=400, w=240, h=140, name="box")
disc = Ellipse(x=900, y=360, w=220, h=220, fill="#d99a06", name="disc")
link = Arrow((0, 0), (10, 10), name="link")
link.start = box.ref.edge_toward(disc.ref.center, 8)
link.end = disc.ref.edge_toward(box.ref.center, 8)
```

On the canvas, release an arrow end over an element to attach it this way.
