---
icon: lucide/compass
---

# Philosophy

ff2 grew out of [FairyFlow](https://github.com/spirali/fairyflow), where a Python script *is*
the scene. That model is powerful for generated animations, but most talks are made of slides
you would rather arrange by hand: move this box a bit, line these three up, reveal that arrow on
the next click. ff2 turns the model around.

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

Expressions are the one place where something stays "live": `label.left = box.ref.right + 10`
keeps the label next to the box when the box moves. An expression is stored as text in the
document, in a small language that cannot run code or touch files.

## Every change is one undoable step

Whatever changes the document, whether a drag on the canvas, a console command, or a `git
checkout` that rewrites a scene file while the editor is open, goes through the same operation
layer. So every change can be undone, a console command is exactly one undo step however much it
did, and a command that fails changes nothing.

The same layer echoes mouse edits into the console as the command they stand for, marked with
`#`. Drag a rectangle and the log shows `rect3.move(42, -10)`, which you can copy into a loop.

## Console first

Every editing action has a console equivalent, and the planned command palette will use the same
names. New capabilities arrive in the console first, and get dedicated buttons and panels once using
them from the console feels slow. Precise work (exact positions, many elements, alignment)
often stays faster in the console anyway.

## What you see is what plays

The canvas, the thumbnails, the pictures in this documentation and, later, the player and every
export use one evaluator and one renderer. There is no second drawing path that could disagree
with the editor.

## Krita draws, ff2 composes

Hand-drawn pictures are made in Krita, which is far better at painting than any slide editor
could be. ff2's job is to make the round trip feel instant: create a drawing, paint, save, and the
slide updates. Raster images are then placed, animated and revealed like any other element.

## Friendly to git

Scene files are written by the editor, not by hand, but they live in git with your talk:

- One JSON file per scene, with stable key and element order, so saving an unchanged scene
  changes nothing and diffs stay small.
- Times are whole milliseconds and coordinates are rounded, so there is no float noise.
- Scene order is data in the manifest, never alphabetical.
- `project.toml` can be edited by hand, and the editor keeps your comments.
- A `git checkout` while the editor is open loads like any other change, and can be undone.

## How it differs from FairyFlow

| | FairyFlow | ff2 |
|---|---|---|
| Source of truth | A Python script per scene | The document; Python edits it |
| Making a slide | Write code, press Ctrl+Enter | Draw and drag, or type a command |
| Animation | `wait()` and `dur=` in code | Keyframes within segments, cues between them |
| Repeating structure | Loops in the scene | A loop in the console creates plain elements |
| Drawing | Layered SVG and ORA files | Krita, reloaded on every save |

FairyFlow is still the better choice when an animation is *computed*: algorithm visualizations,
data-driven charts, or anything you want to regenerate from parameters. ff2 is for talks you
compose by hand, with the console as a power tool.

!!! todo "Player and export"
    Presenting from a standalone player and exporting to a package or PDF come after the MVP.
    See [Present](guides/present.md) and [Export](guides/export.md).
