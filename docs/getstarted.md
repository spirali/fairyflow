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
whether to create one and whether it should be light, the default, or dark (see
[Creating a project](guides/project-files.md#creating-a-project)).

The terminal then says what is running, and adds a line for each thing the editor does:

```text
  Fairy
     Flow  2.0.0

  Project  ~/talks/my_talk
  Editor   started a new process (pid 41823); it stops when you quit here
  Address  http://127.0.0.1:43123/#secret=…
  o open in browser · q quit · Ctrl+C quit
  ──────────────────────────────────────────
  14:02:07  browser connected (editor)
  14:02:11  saved 2 files (×5)
  14:03:40  problem: prologue.py line 4: NameError: name 'Rectt' is not defined
  14:05:02  browser disconnected (editor)
```

Press O to open the window again and Q to stop the editor. Ctrl+C stops it too. Closing the
window leaves it running. Saves that follow each other share a line, which counts them.

Running the command again while the editor runs opens another window on it and returns at once.
Its terminal says `reusing the process already running for this project (pid 41823)`.

When the output is not a terminal, or `NO_COLOR` is set, the same lines are printed as plain text
and the keys are off. With `--no-browser`, no window opens, and when standard output is piped or
redirected the address is printed there, alone on its line, for scripts to read.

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
