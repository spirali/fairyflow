---
icon: lucide/boxes
---

# Concepts

A project is an ordered list of scenes. Each scene is a tree of elements on a timeline, which
cues split into segments.

## Project

A folder with a manifest (`project.toml`) and one file per scene. The manifest holds the scene
order, the slide resolution (1920×1080 by default, the same for every scene), named
[constants](guides/project-files.md#constants) such as the palette, the [styles](guides/styles.md)
that give elements their look, and font search paths. See
[Project files and git](guides/project-files.md).

## Styles

Every shape, path, text and code element takes its appearance from a [style](guides/styles.md),
except what is set on the element itself. Elements that name none use the built-in style of their
kind (`shape`, `line`, `arrow`, `text` or `code`), so changing that style changes them all.

## Scenes

A scene is one slide with its own elements and timeline. Scenes are independent: an element
belongs to exactly one scene, and nothing carries over from one scene to the next. Their order is
explicit in the manifest, never alphabetical.

```python
project.scenes            # every scene, in order
project.add_scene("results")
scene.name = "intro"      # the current scene
```

## Elements and IDs

Every element gets a short, automatic ID by kind: `rect3`, `text1`, `img2`. The ID never changes
and is unique within its scene. A name is optional: it is only there when you give one, and an
element without a name is shown and reached by its ID. In the console you can use either:

```fairyflow
box = Rect(x=200, y=300, w=400, h=240, name="box")
Text("rect1 is also called box", size=56, x=700, y=380)
```

## Groups

Elements form a tree. A **group** holds other elements so they move, scale, rotate and fade
together, and it can lay them out as a **row** or a **column** that rearranges itself when a child
changes. See [Groups, rows and columns](guides/groups.md).

```fairyflow
Row(*[Rect(w=200, h=120 + i * 60) for i in range(4)], gap=40, align="end", x=200, y=300)
```

## Cues and segments

A **cue** is a point where playback pauses and waits for a click. Cues split the scene's timeline
into **segments**, numbered from 1. A segment is the unit of playback: Next plays the current
segment to its cue, Back plays it in reverse.

```fairyflow show="cues"
Text("Before the cue", size=64, x=200, y=300)
cue("more")
later = Text("After the cue", size=64, color="#d99a06", x=200, y=500)
later.born = 2
```

A cue can have a name (`"more"` above), so you can refer to it instead of counting.

## Lifetimes

An element exists in a range of segments: it is **born** at the start of one segment and
**dies** at the end of another. Outside its lifetime it is not drawn, and its row in the element
tree is dimmed. Appearing does not imply a fade; a fade is a separate opacity animation.

```python
title.born = 2          # appears in segment 2
title.dies = "more"     # gone after the cue called "more"
title.always()          # exists for the whole scene again
```

## Keyframes

Within a segment, properties animate with **keyframes**: values at times measured in seconds
from the start of that segment. Lengthening one segment's animation never moves the keyframes of
another; later segments simply start later.

```fairyflow animate
box = Rect(x=200, y=400, w=240, h=240)
cue()
box.key(x=200, at=0)
box.key(x=1400, rotation=90, at=1.5, ease="ease-in-out")
```

Animations do not cross cues: a segment's keyframes finish before its closing cue.

## Expressions

A property can be defined by an expression instead of as a fixed number: it reads other elements
or group variables and is worked out again when they change. Anchors name points on an element's
box: `center`, `left`, `right`, `top`, `bottom` and the four corners.

```fairyflow
box = Rect(x=300, y=360, w=420, h=260, name="box")
label = Text("follows the box", size=48, name="label")
label.left = box.ref.right + 30
```

When `box` moves, `label` moves with it. Expressions are stored in the document as text, and
form a dependency graph that the editor resolves for every frame. See [Expressions](guides/expressions.md).

## Components

A **component** is an element whose children a Python function, a **generator**, builds from
parameters and the size of its box: a chart from a list of numbers, a stack of labelled cells.
Change a parameter or resize the box and the children are built again.

```fairyflow prologue="bars.py"
Component("bars", x=510, y=240, w=900, h=560, values=[3, 5, 2, 6], name="chart")
```

What the generator made is stored in the scene like any other element, so the slide plays and
exports without running it. See [Programmable components](guides/components.md).

## Project code

A project can carry Python code in `prologue.py`: helper commands for the console,
[functions](guides/expressions.md#python-functions) that expressions call, and component
generators. It runs while you edit, never while the talk plays: the results are stored, and a
project opens and plays even without it. See [prologue.py and helpers](guides/prologue.md).
