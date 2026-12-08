---
icon: lucide/film
---

# Animation

Animation in FairyFlow has two layers: **cues and lifetimes** decide what exists on each click, and
**keyframes** animate properties within a segment.

## Cues and segments

Cues split a scene into segments. Playback pauses at each cue, and the strip above the timeline
shows one thumbnail per segment.

```python
cue("reveal")                        # at the playhead
scene.segments["reveal"].cue = "now" # rename it
playhead.go(2, 0.5)                  # segment 2, half a second in
```

On a static segment, `cue()` adds a new empty segment after the playhead. Inside an animated segment
it splits that segment at the playhead.

## Lifetimes

An element exists in a range of segments. Outside it, it is not drawn, and its row in the element
tree is dimmed.

!!! console

    ```fairyflow show="cues"
    Text("Always here", size=64, x=200, y=200)
    cue()
    cue()
    second = Text("From segment 2", size=64, color="#d99a06", x=200, y=400)
    second.born = 2
    brief = Text("Only in segment 2", size=64, color="#1f9aab", x=200, y=600)
    brief.born = 2
    brief.dies = 2
    ```

    ```python
    title.born = 2
    title.dies = "reveal"
    title.always()
    title.born_here(fade=0.3)            # born in the playhead's segment, fading in
    sel.stagger_births(cues=True)        # one per segment
    ```

!!! editor

    The lifetime of the selected element shows as a bar under the
    [segment strip](editor.md#the-segment-strip)'s thumbnails; drag its ends to change it. Press
    **B** to make the selection born in the playhead's segment with a fade, or Shift+B without.

    ```fairyflow-shot crop="strip" show_code="false"
    Text("Always here", size=64, x=200, y=200)
    cue()
    cue()
    brief = Text("Only in segment 2", size=64, color="#1f9aab", x=200, y=600)
    brief.born = 2
    brief.dies = 2
    brief.select()
    --- gui
    mark testid:strip-lifetime 1 "Drag an end to change the lifetime"
    ```

## Keyframes

Keyframes change a property within a segment. Times are in seconds from the segment's start.

!!! console

    ```fairyflow animate
    box = Rect(x=200, y=420, w=240, h=240)
    cue()
    box.key(x=200, at=0)
    box.key(x=1400, at=1.5, ease="ease-in-out")
    box.key(rotation=0, fill="#6c5fd0", at=0)
    box.key(rotation=180, fill="#d99a06", at=1.5)
    ```

    ```python
    sel.key(opacity=0)                   # at the playhead
    print(box.keys("x"))                 # (segment, seconds, value, ease) for each key
    box.clear_key("x")
    ```

!!! editor

    Turn on **Rec** in the timeline header, move the playhead, and change the property on the
    canvas or in the Properties panel: the change becomes a keyframe (see
    [Record mode](#record-mode)). Without Rec, click a property's label in the Properties panel
    and choose **Add keyframe here**, or double-click its track in the timeline (see
    [Editing keyframes in the timeline](#editing-keyframes-in-the-timeline)).

Position (`x`, `y`), `scale`, `rotation`, `opacity`, the four `clip_*` sides, `fill`, `stroke_color`, `stroke_width`,
`dash` and `dash_offset` can
be animated, and so can the size (`w`, `h`) of a rectangle, ellipse, image, group or component, a
path's or arrow's whole `shape` and an arrow's fixed end, as `end_x` and
`end_y`; see [Paths and arrows](paths-arrows.md). The easings are `linear`, `ease-in`, `ease-out`, `ease-in-out` and `step`; without `ease=`, a key gets the project's default, `ease-in-out` unless changed in the project settings. Values only
change between keys in the same segment, and otherwise hold.

## Clipping and wipes

Every element can be clipped: `clip_left`, `clip_top`, `clip_right` and `clip_bottom` are the
fractions (0 to 1) of that side that are cut away. They are fractions of what the element draws,
so a rectangle's stroke and an arrow's heads are included, and a group's is the area of its
children. A side at 0 is not cut at all. Clipping changes only what shows: the element keeps its
size and position for layout, anchors and arrows, and the part that is cut away takes no clicks.
With an element selected, the editor outlines the part that shows, fainter, inside the usual
outline.

Keying a side is a wipe by hand. This one reveals the bar from its left edge, left to right:

```fairyflow animate
bar = Rect(x=360, y=420, w=1200, h=240)
cue()
bar.key(clip_right=1, at=0, ease="linear")
bar.key(clip_right=0, at=1.5, ease="ease-out")
```

`wipe_in` and `wipe_out` write those keys for you, at the start or end of the segment the element
is born or dies in, as `fade_in` and `fade_out` do. A direction is the way the moving edge
travels: `"right"`, `"left"`, `"down"`, `"up"`, or `"center-x"`, `"center-y"` and `"center"` to
open from the middle. A wipe in to the right reveals from the left edge, and a wipe out to the
right hides from the left edge:

```fairyflow animate
title = Text("Wiped in", size=96, x=600, y=420)
cue()
title.wipe_in = ("right", 0.8)
```

```python
title.clip_right = 0.5               # the left half shows
title.clip = (0, 0, 0.5, 0)          # left, top, right, bottom: the same
title.clip = None                    # no clip
title.wipe_out = "down"              # 0.3 seconds
title.wipe_in                        # ("right", 0.8), None, or "custom"
title.born_here(wipe=("up", 0.4))    # born in this segment and wiped in
bars.stagger_births(cues=True, wipe="right")
bar.reveal("right", 0.4, at=2)       # hidden before 2 s, whole from 2.4 s
bar.hide("left", 0.3, at=4)
```

`wipe_in` reads `"custom"` when the clip is animated in some other way at that end, and then it
is not changed; edit the keys. Setting `None` removes only the keys the wipe wrote. A clip can be
[bound](expressions.md) too, such as `bar.clip_right = expr("1 - scene.progress")`.

## Moving dashes

Animating the `dash_offset` of a [dashed](shapes.md#dashes-and-line-ends) outline makes its dashes
travel along it, which shows a direction or a flow. A growing offset moves them towards the path's
start, so key it downwards to move them the other way:

```fairyflow animate
a = Arrow((300, 540), (1620, 540), stroke_width=10, dash=[40, 20])
cue()
a.key(dash_offset=0, at=0, ease="linear")
a.key(dash_offset=-240, at=2, ease="linear")
```

The offset also takes an [expression](expressions.md), such as
`a.dash_offset = expr("deck.progress * -600")`.

The pattern itself animates with keys. Two patterns with the same number of lengths blend length by
length, so half way from `[12, 6]` to `[4, 4]` is `[8, 5]`. With different numbers of lengths, such
as from solid `[]` to `[12, 6]`, the earlier pattern holds until the later keyframe:

```python
l.key(dash=[12, 6], at=0)
l.key(dash=[4, 4], at=1)
```

A pattern takes no expression. `line_cap` cannot be animated. In the editor, changing the pattern
between two keyframes with record off keys it at the playhead, since lengths cannot be shifted
below 0.

## Animating gradients

A [gradient fill](shapes.md#gradients) is keyed like a color. Gradients with the same number of
stops blend stop by stop, their positions and colors, and their angles blend too. A solid color
blends into a gradient, and back, as if it were a gradient of that color throughout:

```fairyflow animate
r = Rect(x=360, y=290, w=1200, h=500, fill="navy")
cue()
r.key(fill="navy", at=0, ease="linear")
r.key(fill=gradient("navy", "gold", angle=90), at=2, ease="linear")
```

Moving a sharp edge sweeps a color across a shape:

```python
r.key(fill=gradient((0, "black"), (0, "white"), angle=90), at=0)
r.key(fill=gradient((1, "black"), (1, "white"), angle=90), at=1)
```

With different numbers of stops, the earlier gradient holds until the later keyframe.

## Playback in the editor

| Key | Action |
|---|---|
| Space | Play the segment |
| Right / Left | Next: play to the next cue. Back: play the last segment in reverse. Back again jumps |
| PgUp / PgDn | Previous or next segment |
| Home / End | Segment start or end |
| `[` / `]` | Previous or next keyframe |
| `,` / `.` | One frame back or forward. With Shift, ten |

## Record mode

With **Rec** on, a change at the playhead creates a keyframe. A change at the end of a segment sets
the segment's end state: the property moves over the whole segment, from its start, so the element
stays where you put it. A property that already has a keyframe at the end just changes that keyframe,
and one with earlier keyframes gets only the end keyframe. Several changes at one cue move together.
Only an empty segment grows, to the default transition length.

To make a start-to-end segment, turn Rec on, make the changes at the end (set the fill to green, say),
and type the length you want in **Duration** in the timeline header: a black rectangle turns green over
1.5 s when you type `1.5`.

With Rec off, a change on a keyframe alters only that keyframe, a change elsewhere on an animated
property shifts its whole track, and a change to a property with no keyframes simply sets it.

```fairyflow-shot crop="timeline" show_code="false"
box = Rect(x=200, y=420, w=240, h=240, name="box")
cue()
box.key(x=200, opacity=0.2, at=0)
box.key(x=1400, opacity=1, at=1.5, ease="ease-in-out")
playhead.go(2, 0.75)
box.select()
```

*The timeline shows the keyframes of the current segment.*

## Editing keyframes in the timeline

The timeline shows the keys of the current segment for the selected elements and what is inside
them, or for every animated element when nothing is selected. Each element has a header row with a
◇ wherever one of its tracks has a key, and its property tracks below.

- **Select**: click a key (the playhead moves to it), Shift-click to add or remove one, or drag a
  rectangle across empty track area. Hover a key to see its property, time, value and easing.
- **Move**: drag a selected key, and every selected key moves with it. Keys land on whole frames,
  and snap to the playhead and to other keys nearby; hold Shift to snap to frames only. A key
  dropped on another key of the same property replaces it, and nothing goes below 0. Esc cancels
  the drag. The segment's length follows its last key; other segments keep their timing.
- **Easing**: right-click a key and choose **Ease**. A key's easing is how the value approaches
  it, so the first key of a segment has none to show (it is drawn fainter). The marker's shape
  shows the easing:

    | Shape | Easing |
    |---|---|
    | ● circle | ease-in-out, the default |
    | ◆ diamond | linear |
    | teardrop pointing left | ease-in: starts slowly, arrives fast |
    | teardrop pointing right | ease-out: arrives slowly |
    | ■ square | step: holds, then jumps |
- **Add**: double-click a track to add a key holding the value the track has at that moment, so
  nothing jumps. A selected element's animated properties show even in a segment where they have no
  keys yet, so an empty segment can take keys this way: its track area spans 2 s, shaded because
  the segment is still a single frame.
- **Hold**: right-click a track and choose **Hold previous value here** to add a key with the
  value of the last key before that time, so the property stays still until then and moves only
  after it. The ◆ menu in the Properties panel does the same at the playhead.
- **Wait and Remove time**: in the timeline header, set an amount (0.5 s by default) and press
  **Wait** (hourglass) to insert that much time at the playhead: every key after it moves later, a
  motion passing through the playhead pauses there, and at the segment's end the segment simply gets
  longer, so the step holds before its cue. The playhead moves to the end of the inserted time.
  **Remove time** (scissors) takes up to that much time out
  after the playhead, deleting the keys inside it. A segment can now last longer than its last key.
- **Duration**: the field in the timeline header shows how long the current segment lasts. Type a new
  length and every keyframe in the segment, of every element, moves in proportion, rounded to whole
  frames, so the animations get slower or faster and keep their shape. A segment with keyframes can't
  be made shorter than a frame, and other segments keep their timing. To add a hold without slowing
  anything, use Wait at the segment's end.
- **Idle time**: the time from a segment's last key to its end (all of it, in a segment with no
  keys) is hatched in yellow and tagged **idle**. Nothing changes there, so when presenting, Next
  plays it with no visible effect before the cue: the press seems ignored. Waiting *before* a key
  is not idle. Right-click the tag, or the segment's thumbnail, and choose **Remove idle time** to
  end the segment at its last key; the console writes it as `scene.remove_time(...)`.
- **Delete**: press Delete with keys selected, or right-click a track for **Clear track in this
  segment**.
- **Fold**: the caret on a header row hides its tracks behind a band from the first to the last
  key. A group collapsed in the element tree shows as one row for everything inside it, and
  expanding it in either place expands both. Drag a band to move every key under it.
- **Stretch**: with keys selected over some time, Alt-drag one of the bars at either end of the
  selection to make it faster or slower, about the other end.
- **Zoom**: Ctrl+wheel zooms the track area about the pointer, a sideways or Shift+wheel scrolls,
  and **Fit segment** shows the whole segment again. While playing, the view follows the playhead.

Every edit is one undo step and is echoed as a console command, which does the same:

```python
box.shift_keys(0.2, "x", at=1)        # move the x key at 1 s by 0.2 s
box.shift_keys(-0.5)                  # every key of box in this segment
box.ease_keys("ease-out", "x", at=1)
box.stretch_keys(1.5, about=0)        # 50% slower, from the segment start
box.clear_keys("opacity", at=0.3)
box.key("x", at=0.3)                  # a key holding x where it is at 0.3 s
box.key("x", at=0.6, hold=True)       # stay at the previous key's x until 0.6 s
scene.insert_time(0.5)                # wait half a second at the playhead
scene.remove_time(0.5, at=1)          # and take it out again
scene.segments[1].duration = 1.5      # retime segment 2 to 1.5 s
scene.pick("rect1", "rect2").shift_keys(0.5)
```

`at` takes one time or a list, in seconds, and `segment` a number or cue name; both default to
every key in the playhead's segment.

!!! todo "Custom easing"
    Custom easing curves, idle and looping animations are planned later, or never.
