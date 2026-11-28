---
icon: lucide/sparkles
---

# About ff2

<p align="center">
  <img src="assets/logo.png" alt="ff2 logo" width="380"/>
</p>

!!! todo "Placeholder logo and name"
    The logo is borrowed from FairyFlow, and `ff2` is a temporary name. Both change once the
    project has its own.

**ff2** is an editor for animated presentation slides. You build slides with the mouse, and a
Python console does the precise and repetitive edits: "ten evenly spaced boxes", "move
everything on the right 200 px". Cues pause the animation, code slides are first-class, and
hand-drawn images go through Krita. The slides themselves are a document you edit, never a
script.

```fairyflow-shot typed="scene.find(lambda e: e.y > 500)" show_code="false"
title = Text("<text size='96' weight='bold'>Animated slides</text>", x=160, y=120, name="title")
row = [Rect(x=160 + i * 330, y=560, w=280, h=280, corner_radius=24) for i in range(5)]
Code("for box in scene.find(lambda e: e.y > 500):\n    box.fill = 'gold'", language="python", x=160, y=330, size=40)
```

*The editor: scenes and elements on the left, the slide in the middle, the console and timeline
below. While you type, the elements a command would affect glow on the canvas.*

## Key features

- **Direct manipulation:** draw, select and drag on the canvas, with linear undo.
- **A Python console:** every edit can be typed, and every mouse edit is echoed as the command it
  stands for, so it can be copied and reused.
- **Cues and segments:** cues split a scene into segments, and playback pauses at each one.
  Elements appear and disappear on segment boundaries, and keyframes animate within a segment.
- **Code slides:** highlighted code with tags you can point at, attach notes to and reveal.
- **Expressions and variables:** bind a property to another element or to a group variable
  (`label.left = box.ref.right + 10`), and it follows when they change.
- **Arrows and paths:** arrows whose ends attach to elements, tags and code lines and follow them,
  with heads and curves, and Bézier paths drawn with the pen and animated node by node.
- **Krita for drawing:** new drawings open in Krita, and the slide updates every time you save.
- **Friendly to git:** one machine-written file per scene with stable ordering, and changes on disk
  load into the open editor as undoable edits.

## Where to go next

- [Philosophy](philosophy.md): why the document, not a script, is the source of truth.
- [Get started](getstarted.md): install ff2 and make a first slide.
- [Tutorial](tutorial/index.md): build a small talk step by step.
