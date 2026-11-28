---
icon: lucide/rocket
---

# Get started

## Install

FairyFlow runs on Linux, and Wayland is the supported desktop. Building it needs Rust, Node 20.19 or
newer, Python 3.12 or newer and [uv](https://docs.astral.sh/uv/).

```bash
git clone <repository-url> fairyflow   # the public URL comes with the first release
cd fairyflow
scripts/build_package.sh
uv tool install target/wheels/fairyflow-*.whl
```

!!! todo "Packages"
    A published package (`pip install …`) comes with the first release. Until then, build it from
    the repository as above.

## Open a project

```bash
fairyflow open my_talk
```

This opens the project in a browser window. If the folder has no project yet, it first asks
whether to create one and whether it should be dark or light (see
[Creating a project](guides/project-files.md#creating-a-project)).
Stop the editor with Ctrl+C in the terminal. Closing the window leaves it running, and running
the command again opens the window again.

Edits are saved automatically. There is no Save command.

## A tour of the editor

```fairyflow-shot show_code="false"
Text("<text size='88' weight='bold'>Hello, FairyFlow</text>", x=160, y=140, name="title")
box = Rect(x=160, y=420, w=420, h=260, corner_radius=20)
Ellipse(x=700, y=420, w=260, h=260, fill="#f5c542")
cue()
box.select()
```

- **Scenes** (top left): the slides of the project, in order. Drag to reorder.
- **Elements** (left): the current scene's elements, with their IDs, names and lifetimes.
- **Canvas** (middle): the slide at the playhead. Select, drag and draw here.
- **Properties** (right): the selected element's properties, such as the source of a text.
- **Console** (bottom left): Python commands that edit the document.
- **Segment strip and timeline** (bottom right): one thumbnail per segment, and the keyframes of
  the current segment.

## A first slide

Pick the rectangle tool (R) and drag on the canvas, or type in the console and press Shift+Enter:

```fairyflow
title = Text("<text size='96' weight='bold'>My first slide</text>", x=160, y=140)
Rect(x=160, y=380, w=500, h=300, corner_radius=24)
```

Every element gets an automatic ID (`text1`, `rect1`), shown in the element tree. From the next
command on, the console knows each element by its ID:

```python
rect1.fill = "#f5c542"
rect1.w = 900
```

Within one command, use the value a constructor returns:

```fairyflow
title = Text("<text size='96' weight='bold'>My first slide</text>", x=160, y=140)
box = Rect(x=160, y=380, w=500, h=300, corner_radius=24)
box.fill = "#f5c542"
box.w = 900
```

## Next steps

- [Tutorial](tutorial/index.md): build a small talk with cues, code and a drawing.
- [Concepts](concepts.md): scenes, segments, lifetimes, expressions and variables.
- [The console](guides/console.md): everything the console does besides running commands.
