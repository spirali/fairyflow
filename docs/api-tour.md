---
icon: lucide/map
---

# API tour

A tour of the console by task. Every example is one console cell, run on an empty scene. For every
name and argument, see the [API reference](reference/index.md).

## Creating elements

Constructors create an element in the current scene and return it. Positions and sizes are slide
pixels; what you leave out comes from the element's [style](guides/styles.md).

```fairyflow
Rect(x=160, y=160, w=360, h=220, corner_radius=20)
Ellipse(x=600, y=160, w=220, h=220, fill="#d99a06")
Line(x=900, y=160, x2=1300, y2=380, stroke="#1f2330", stroke_width=6)
Text("Text with <text color='#1f9aab'>markup</text>", size=64, x=160, y=520)
Code("print('hello')", language="python", x=160, y=720, size=56)
Image("assets/fairy.kra", x=1300, y=500, w=420)
Path([(0, 0), Node(120, -90, out=(80, 0), smooth=True), (240, 0)], x=1300, y=320, stroke_width=6)
Arrow((560, 760), (900, 900), end_head="chevron", stroke_width=4)
```

Reference: [element constructors](reference/constructors.md).

## Changing properties

Every element is an object with properties. Reading and setting them works like plain Python:

```fairyflow
box = Rect(x=160, y=300, w=360, h=220)
box.x += 400
box.w = box.w * 2
box.fill = "#d94452"
box.rotation = -6
box.name = "hero"
print(box.id, box.name, box.x)
```

Reference: [Element](reference/element.md).

## Selecting and bulk editing

`scene.find()` returns the elements that match a test, and setting a member on a collection sets it on
every element:

```fairyflow
for i in range(10):
    Ellipse(x=120 + i * 170, y=440, w=140, h=140)
right = scene.find(lambda e: e.x > 960)
right.fill = "#d99a06"
right.move(0, 160)
```

`sel` is the canvas selection, and `.select()` sets it from code:

```python
sel.fill = "red"
sel[0].x = 100
scene.find(lambda e: e.kind == "text").select()
```

Reference: [Collections](reference/collection.md), [Scene](reference/scene.md).

## Relations

Anchors place one element relative to another, and keep it there:

```fairyflow
box = Rect(x=300, y=360, w=420, h=260)
label = Text("stays to the right", size=44)
label.left = box.ref.right + 30
box.move(200, -100)
```

Reference: [`ref`](reference/element.md#fairyflow.Element.ref), [Expression language](reference/expressions.md), [Expressions guide](guides/expressions.md).

## Layout commands

```fairyflow
for i in range(6):
    Rect(x=150 + i * 90, y=200 + (i % 3) * 170, w=120 + i * 20, h=120)
boxes = scene.elements
boxes.align("left")
boxes.distribute_v(gap=30)
```

```fairyflow
grid(Ellipse(w=120, h=120, fill="#1f9aab"), cols=8, rows=3, gap=60, at=(220, 200))
```

Reference: [`align`](reference/collection.md#fairyflow.Collection.align),
[`distribute_h`](reference/collection.md#fairyflow.Collection.distribute_h), [`grid`](reference/names.md#fairyflow.grid).

## Cues and lifetimes

```fairyflow show="cues"
title = Text("Three reasons", size=72, weight="bold", x=160, y=120)
reasons = [Text(f"{n}. {r}", size=52, x=200, y=300 + i * 100)
           for i, (n, r) in enumerate([(1, "Clarity"), (2, "Pacing"), (3, "Focus")])]
scene.pick(*[r.id for r in reasons]).stagger_births(start=1, cues=True)
```

Reference: [`cue`](reference/names.md#fairyflow.cue), [`born`](reference/element.md#fairyflow.Element.born),
[`stagger_births`](reference/collection.md#fairyflow.Collection.stagger_births).

## Keyframes

```fairyflow animate
ball = Ellipse(x=160, y=700, w=160, h=160, fill="#d99a06")
cue()
ball.key(x=160, y=700, at=0)
ball.key(x=900, y=200, at=0.8, ease="ease-out")
ball.key(x=1600, y=700, at=1.6, ease="ease-in")
```

Reference: [`key`](reference/element.md#fairyflow.Element.key), [Playhead](reference/playhead.md).

## Scenes

```python
intro = project.scenes["intro"]
results = project.add_scene("results")
results.open()                           # show it when the command finishes
intro.duplicate("intro-short")
print([s.name for s in project.scenes])
```

Reference: [Project](reference/project.md), [Scenes](reference/scenes.md).

## A prologue helper

Helpers in the project's `prologue.py` are part of the console:

```fairyflow prologue="callout.py"
box = Rect(x=300, y=360, w=420, h=260)
callout("look here", box)
```

See [prologue.py and helpers](guides/prologue.md).
