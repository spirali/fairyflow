---
icon: lucide/zoom-in
---

# Zoom

**Reference:** [`Group()`](../reference/constructors.md#fairyflow.Group)

A group, row or column can magnify its children inside its own box, to bring a detail closer while
the slide around it stays put: one line of code, a corner of a diagram, a cell of a table.

## Zoom groups

A group's `zoom` says how much larger its children are drawn, and `focus` which point of its
content is drawn at the centre of its box. The box itself never changes size or place, so the
layout around the group does not move. A group with a zoom other than 1 is a **zoom group**.

- **zoom:** 1 shows the children as they are, 2 twice as large. It must be greater than 0.
- **focus:** a point in the group's own coordinates, where its children are placed. Without one,
  the focus is the centre of the box. `focus = None` goes back to it.
- **Clip to box:** a zoom group cuts its children at its box, so what is magnified stays inside
  it. `zoom_clip = False` lets them spill over. Groups that are not zoomed never cut their
  children.

Give a zoom group a fixed size with `w` and `h`. A group sized from its children would change its
box as they move, and the zoom would have nothing steady to fill.

!!! console

    ```fairyflow
    frame = Rect(x=0, y=0, w=800, h=400, fill="#e6e3f3")
    detail = Rect(x=520, y=240, w=140, h=60, fill="#d99a06")
    zoom1 = Group(frame, detail, w=800, h=400)
    zoom1.place(560, 340)
    zoom1.zoom = 2.5
    zoom1.focus = detail.ref.center
    ```

    `zoom1.zoom_clip = False` lets the children spill over the box.

!!! editor

    Select the group and open its **Layout** tab. The **Zoom** line at the bottom says the current
    zoom, such as `Zoom · 2.5×`, and `(keyed)` or `(bound)` when it is animated or set by an
    expression. Click it to unfold **zoom**, **focus** and **Clip to box**. It starts unfolded for
    a group that is zoomed.

## Drawn and stored positions

Everything you read about a child of a zoom group is where it is drawn: `detail.x`, `detail.w` and
expressions such as `detail.ref.right` give slide pixels on the magnified picture. Setting a
position works the same way: `detail.x = 300` puts the child where it is drawn at 300. Clicks and
the selection outline follow what is drawn too. A part cut off by the box takes no clicks.

The focus is the exception: it is in the group's own coordinates, as the children were placed
before the zoom, so it does not move as the zoom changes. An expression for the focus, such as
`detail.ref.center`, is measured there too.

## Animating a zoom

`zoom` and `focus` can be keyed. The zoom changes geometrically, so from 1 to 4 it is 2 halfway,
and the picture seems to approach at an even pace. Keyed at the same moments, zoom and focus move
together: the camera heads straight for the new focus instead of drifting past it.

```fairyflow animate
frame = Rect(x=0, y=0, w=800, h=400, fill="#e6e3f3")
detail = Rect(x=520, y=240, w=140, h=60, fill="#d99a06")
zoom1 = Group(frame, detail, w=800, h=400)
zoom1.place(560, 340)
cue()
zoom1.key(zoom=1, focus=(400, 200), at=0)
zoom1.key(zoom=3, focus=(590, 270), at=1.2)
```

## Zooming to a target

`zoom_to()` works out the keys for you: it fits an element inside the group, or a tag or some
lines of one, into the box, and keys zoom and focus together so the target heads straight for the
centre. `zoom_out()` goes back to 1× and the centre of the box.

```fairyflow animate
code = Code("""def area(w, h):
    «ret:return» w * h

print(area(3, 4))""", language="python", x=40, y=40, size=48)
view = Group(code, w=1200, h=500)
view.place(360, 290)
cue()
view.zoom_to(code.line(4), at=0.2)
view.zoom_to(code.tag("ret"), pad=120, at=1.4)
view.zoom_out(at=2.6)
```

- **target:** an element inside the group, `code.line(n)`, `code.lines(a, b)`, `code.tag("name")`,
  or a reference such as `code.ref.tag("ret")`.
- **pad:** the space around the target, in slide pixels at the final zoom: 40 by default.
- **fit:** `"contain"` shows all of it (the default), `"width"` fills the box's width and
  `"height"` its height.
- **duration, at, ease:** the move takes `duration` seconds (0.6 by default; 0 writes one key) from
  `at` seconds into the playhead's segment, the playhead's time by default. The segment gets
  longer if the move runs past its end. Keys at other moments stay.

Each call is one undo step.

Both can also be bound with an expression, for example `zoom1.focus = code1.ref.tag("ret").center`
to keep a tagged part of a code block in the middle.

## Zooming the whole slide

The slide has a camera of its own, with the same `zoom` and `focus`. It magnifies everything on
the slide while the background keeps filling it. Its focus is a point in slide coordinates, drawn
at the centre of the slide, and `scene.focus = None` goes back to the centre.

!!! console

    ```fairyflow
    frame = Rect(x=400, y=300, w=800, h=400, fill="#e6e3f3")
    detail = Rect(x=900, y=500, w=140, h=60, fill="#d99a06")
    scene.zoom = 2
    scene.focus = detail.ref.center
    ```

    Only `zoom` and `focus` can be keyed or bound on a scene: `scene.key(zoom=1, at=0)`,
    `scene.bind("zoom", expression)` and `scene.keys("zoom")` work as they do on a group.

!!! editor

    Click the slide button at the top of the **Elements** tree, which shows the scene's name. The
    panel then has a **Camera** tab with **zoom** and **focus**, next to the slide's **Variables**.
    The camera's keys lead the timeline, under **slide**. Esc or a click on empty canvas selects
    nothing again.

`scene.zoom_to()` and `scene.zoom_out()` take the arguments of the group's helpers, with the slide
as the box:

```fairyflow animate
title = Text("Zoom", x=200, y=160, size=120)
detail = Rect(x=1200, y=700, w=300, h=160, fill="#d99a06")
cue()
scene.zoom_to(detail, at=0.2)
scene.zoom_out(at=1.6)
```

Positions on a zoomed slide are still in the slide's own coordinates: `title.x = 100` means the
same with the camera at 1× or 4×, and dragging an element on the canvas moves it under the
pointer.

## Flat view and the camera frame

!!! editor

    The toggle at the top left of the canvas, **As played / Flat 1×**, or the **Z** key, shows the
    slide unzoomed: zoom groups and the slide camera draw their content at 1× and without
    clipping, so you see all of it. Select a zoom group, or the slide, and its camera is drawn as
    a frame on the content: the part its box shows, with the rest darkened. The chip above the
    frame says the zoom, such as `2.8×`, and `◆ f 24 · 2.8×` when the camera has a key at the
    playhead.

    - **Drag the border or the chip** to move the focus. The frame follows the pointer.
    - **Drag the handle** at the bottom right corner to scale the frame about its opposite
      corner. This sets the zoom and the focus together, keeping the box's proportions.

    Both follow the usual rules for animated properties: with **Rec** on, or on a camera that is
    already keyed, they key the camera at the playhead; otherwise they set it. Each drag is one
    undo step, echoed as `zoom1.key(zoom=2.8, focus=(310, 140))` or `zoom1.focus = (310, 140)`,
    and `scene.…` for the slide.

    In the flat view clicks and drags work on what is drawn: a child of a zoom group is picked and
    moved where it is shown unzoomed. Thumbnails, Present, Play and export always show the slide
    as played.
