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
Text("<text size='56'>rect1 is also called box</text>", x=700, y=380)
```

Elements form a tree: groups, rows and columns hold other elements.

## Cues and segments

A **cue** is a point where playback pauses and waits for a click. Cues split the scene's timeline
into **segments**, numbered from 1. A segment is the unit of playback: Next plays the current
segment to its cue, Back plays it in reverse.

```fairyflow show="cues"
Text("<text size='64'>Before the cue</text>", x=200, y=300)
cue("more")
later = Text("<text size='64' color='#f5c542'>After the cue</text>", x=200, y=500)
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
label = Text("<text size='48'>follows the box</text>", name="label")
label.left = box.ref.right + 30
```

When `box` moves, `label` moves with it. Expressions are stored in the document as text, and
form a dependency graph that the editor resolves for every frame. See [Expressions](guides/expressions.md).
