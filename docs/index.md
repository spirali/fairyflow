---
icon: lucide/sparkles
---

# About FairyFlow

<p align="center">
  <img src="assets/logo.png" alt="FairyFlow logo" width="380"/>
</p>

**FairyFlow 2** is an editor for animated presentation slides. You build slides with the mouse, and a
Python console does the precise and repetitive edits: "ten evenly spaced boxes", "move
everything on the right 200 px". Properties can be formulas that follow other elements, and
Python components build whole charts and diagrams from parameters. The slides themselves are a
document you edit, never a script.

```fairyflow-shot typed="scene.find(lambda e: e.y > 500)" show_code="false"
title = Text("Animated slides", size=96, weight="bold", x=160, y=120, name="title")
row = [Rect(x=160 + i * 330, y=560, w=280, h=280, corner_radius=24) for i in range(5)]
Code("for box in scene.find(lambda e: e.y > 500):\n    box.fill = 'gold'", language="python", x=160, y=330, size=40)
```

*The editor: scenes and elements on the left, the slide in the middle, the console and timeline
below. While you type, the elements a command would affect glow on the canvas.*

## What it is like

FairyFlow borrows one idea from each of these tools:

| Like… | In FairyFlow |
|---|---|
| **Inkscape** | An interactive vector editor: draw, select and drag shapes, paths and arrows on a canvas. |
| **PowerPoint** | Slides first: a talk is a list of slides, revealed and animated click by click. |
| **Excel** | Any property can be a formula, `label.top = photo.ref.bottom + 20`, worked out again whenever what it reads changes. |
| **Blender** | A Python console next to the canvas, and every mouse edit is echoed there as the command it stands for. |
| **[Nelsie](https://github.com/spirali/nelsie)** | Slides are programmable: helpers and components written in Python build many elements at once. |

Unlike a slide library, the code is optional and the talk is never a program: what code makes is
stored in the document, and an exported talk plays without any Python. See [Philosophy](philosophy.md).

Throughout these pages, a purple **Console** box shows how to do something with commands and an
orange **Editor** box shows the same with the mouse; see
[Console and editor boxes](getstarted.md#console-and-editor-boxes).

## Key features

- **Direct manipulation:** draw, select and drag on the canvas, with linear undo.
- **A Python console:** every edit can be typed, and every mouse edit is echoed as the command it
  stands for, so it can be copied and reused.
- **Cues and segments:** cues split a scene into segments, and playback pauses at each one.
  Elements appear and disappear on segment boundaries, and keyframes animate within a segment.
- **Code and math:** highlighted code with tags you can point at, attach notes to and reveal, and
  formulas typeset with Typst.
- **Expressions and variables:** bind a property to another element or to a group variable
  (`label.left = box.ref.right + 10`), and it follows when they change.
- **Programmable components:** a Python function builds an element's children from parameters,
  such as a chart from a list of numbers; change a parameter and they are rebuilt.
- **Layout:** groups, rows and columns that rearrange themselves, and one-shot align, distribute
  and grid commands.
- **Arrows and paths:** arrows whose ends attach to elements, tags and code lines and follow them,
  with heads and curves, and Bézier paths drawn with the pen and animated node by node.
- **Fills and reveals:** gradient fills and dashed strokes; elements fade or wipe in, and clipping
  reveals them bit by bit.
- **Krita for drawing:** new drawings open in Krita, and the slide updates every time you save.
- **Present and export:** present with a twin view, export to a single-file package for the
  standalone player, or to PDF.
- **Friendly to git:** one machine-written file per scene with stable ordering, and changes on disk
  load into the open editor as undoable edits.

## Where to go next

- [Philosophy](philosophy.md): why the document, not a script, is the source of truth.
- [Get started](getstarted.md): install FairyFlow and make a first slide.
- [Concepts](concepts.md): scenes, elements, cues, expressions and components in a few minutes.
- [Tutorial](tutorial/index.md): build a small talk step by step.
