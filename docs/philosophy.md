---
icon: lucide/compass
---

# Philosophy

Most talks are made of slides you would rather arrange by hand: move this box a bit, line these
three up, reveal that arrow on the next click. Some parts are better written as code: ten evenly
spaced boxes, a chart from a list of numbers, a label that always stays under its picture.
FairyFlow puts both in one editor without making the talk a program.

## The document is the source of truth

A project is a folder of plain data: a manifest and one file per scene. That data is the
presentation. Nothing else is needed to show it, and nothing has to run to rebuild it.

Python is still there, as a console, but it only *changes* the document. When you type

```python
for i in range(10):
    Rect(x=100 + i * 150, y=200, w=100, h=100)
```

you get ten rectangles, and the loop is gone. There is no script to keep in sync with the slide,
and no hidden code that must run before the slide can be shown. The console keeps a history of
what you typed, but only so you can find and reuse a command. Nothing is ever replayed to rebuild
a scene.

Expressions are what stays "live", like formulas in a spreadsheet: `label.left = box.ref.right +
10` keeps the label next to the box when the box moves. An expression is stored as text in the
document, in a small language that cannot run code or touch files.

## Code builds, the document keeps

Some structure is worth writing once as code. A project's `prologue.py` can hold helper commands,
Python functions that expressions call, and [components](guides/components.md): elements whose
children a Python function builds from parameters, such as a chart from a list of numbers. Change a
parameter and the children are built again.

This code runs in the editor, and never in the talk you hand out. A component's children are
stored in the scene file as plain elements, so playing and exporting never run its generator, and
a project still opens when its code is missing or broken. Python functions in expressions are
worked out over the whole scene before you play or export it, and the package keeps the results,
so the [player](guides/export.md) runs no Python at all. A talk that uses no code loses nothing.

## Every change is one undoable step

Whatever changes the document, whether a drag on the canvas, a console command, or a `git
checkout` that rewrites a scene file while the editor is open, goes through the same operation
layer. So every change can be undone, a console command is exactly one undo step however much it
did, and a command that fails changes nothing.

The same layer echoes mouse edits into the console as the command they stand for, marked with
`#`. Drag a rectangle and the log shows `rect3.move(42, -10)`, which you can copy into a loop.

## Console first

Every editing action has a console equivalent, and the command palette (Ctrl+K) uses the same
names. New capabilities arrive in the console first, and get dedicated buttons and panels once using
them from the console feels slow. Precise work (exact positions, many elements, alignment)
often stays faster in the console anyway.

## Two ways, one document

The console and the mouse are two ways into the same document, not two modes. Neither is the
"real" one: select with the mouse and change `sel` in the console, or drag a shape and copy the
command the console echoes for it into a loop. That is why this documentation shows a task both
ways wherever it can, in a **Console** box and an **Editor** box; see
[Console and editor boxes](getstarted.md#console-and-editor-boxes).

## What you see is what plays

The canvas, the thumbnails, the pictures in this documentation, the player and every
export use one evaluator and one renderer. There is no second drawing path that could disagree
with the editor.

## Krita draws, FairyFlow composes

Hand-drawn pictures are made in Krita, which is far better at painting than any slide editor
could be. FairyFlow's job is to make the round trip feel instant: create a drawing, paint, save, and the
slide updates. Raster images are then placed, animated and revealed like any other element.

## Friendly to git

Scene files are written by the editor, not by hand, but they live in git with your talk:

- One JSON file per scene, with stable key and element order, so saving an unchanged scene
  changes nothing and diffs stay small.
- Times are whole milliseconds and coordinates are rounded, so there is no float noise.
- Scene order is data in the manifest, never alphabetical.
- `project.toml` can be edited by hand, and the editor keeps your comments.
- A `git checkout` while the editor is open loads like any other change, and can be undone.

## Where it came from

FairyFlow 2 grew out of [FairyFlow 1](https://github.com/spirali/fairyflow), where a Python script
*is* the scene. FairyFlow 2 turns that around: the document is the talk, and Python is a tool that
edits it and builds parts of it.

A finished talk is [exported](guides/export.md) to a package that a standalone player plays, with
no Python, or to a PDF.
