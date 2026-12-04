---
icon: lucide/arrow-right-left
---

# Coming from FairyFlow 1

FairyFlow 2 borrows a lot from FairyFlow 1, the previous major version, the renderer and the player
in particular, but turns its central idea around: a scene is a document you edit, not a script you
run. See [Philosophy](philosophy.md) for why.

## Concepts side by side

| FairyFlow 1 | FairyFlow 2 |
|---|---|
| A `.ffpy` script per scene | A scene file, edited in the editor and the console |
| Evaluate the script with Ctrl+Enter | Every edit applies at once, and is one undo step |
| `cue()` in the script | Cues split the timeline into segments |
| `wait()` and `dur=` advance a clock | Keyframes at times within a segment |
| `fade_out(dur=1)` | `born`/`dies` for existence, `fade_in`/`fade_out` for fades (opacity keyframes) |
| Clipping, or a rectangle covering part of an element | `clip_left`, `clip_top`, `clip_right`, `clip_bottom`, and `wipe_in`/`wipe_out` or `reveal()`/`hide()` for wipes |
| `stext("…")` with `<tag>` names | `Text("…")` with `<text>` styles and `«name:…»` tags |
| `.align(0.5, 0.5)` | `center_on_slide()`, or an expression such as `title.center = slide.ref.center` |
| Column, row and grid layouts | `Column` and `Row` (groups with a direction), sized groups with alignment, plus one-shot align, distribute and grid commands |
| Layered SVG and ORA images | PNG, SVG and Krita files, reloaded when saved |
| `prologue.py` included in every scene | `prologue.py` adds console helpers, and never runs at playback |
| Sequences of scenes | The scene order in `project.toml` |

## A FairyFlow 1 scene, the FairyFlow 2 way

```python title="FairyFlow 1"
with Scene():
    title = stext("Hello world!").align(0.5, 0.4)
    cue()
    stext("Second point").align(0.5, 0.6)
```

In FairyFlow 2 you would draw the same slide, or type once:

```fairyflow show="cues"
title = Text("<text size='96'>Hello world!</text>")
title.center = slide.ref.center + (0, -100)
cue()
second = Text("<text size='64'>Second point</text>")
second.center = slide.ref.center + (0, 100)
second.born = 2
```

The result is stored as data. Typing the same commands again would add a second copy, not refresh
the first.

## When to stay with FairyFlow 1

FairyFlow 1 remains the better tool when an animation is computed rather than composed: algorithm
visualizations, data-driven charts, anything you want to regenerate from parameters.

A talk is [exported](guides/export.md) to a package for FairyFlow 2's own player, with a twin view, or to
a PDF.

!!! todo "Not here yet"
    Video export, tables, gradients, and FairyFlow 1's camera have no equivalent yet.
