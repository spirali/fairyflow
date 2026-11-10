---
icon: lucide/film
---

# Animation

Animation in ff2 has two layers: **cues and lifetimes** decide what exists on each click, and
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

An element exists in a range of segments. Outside it, it is listed in the tree but not drawn.

```ff2 show="cues"
Text("<text size='64'>Always here</text>", x=200, y=200)
cue()
cue()
second = Text("<text size='64' color='#f5c542'>From segment 2</text>", x=200, y=400)
second.born = 2
brief = Text("<text size='64' color='#56b6c2'>Only in segment 2</text>", x=200, y=600)
brief.born = 2
brief.dies = 2
```

```python
title.born = 2
title.dies = "reveal"
title.always()
title.born_here(fade=0.3)            # or press B, or Shift+B for no fade
sel.stagger_births(cues=True)        # one per segment
```

## Keyframes

Keyframes change a property within a segment. Times are in seconds from the segment's start:

```ff2 animate
box = Rect(x=200, y=420, w=240, h=240)
cue()
box.key(x=200, at=0)
box.key(x=1400, at=1.5, ease="ease-in-out")
box.key(rotation=0, fill="#968ae0", at=0)
box.key(rotation=180, fill="#f5c542", at=1.5)
```

```python
sel.key(opacity=0)                   # at the playhead
print(box.keys("x"))                 # (segment, seconds, value, ease) for each key
box.clear_key("x")
```

Position (`x`, `y`), `scale`, `rotation`, `opacity`, `fill`, `stroke_color` and `stroke_width` can
be animated, and so can a path's or arrow's whole `shape` and an arrow's end, as `end_x` and
`end_y` (its position, or its offset when attached); see [Paths and arrows](paths-arrows.md). The easings are `linear`, `ease-in`, `ease-out`, `ease-in-out` and `step`. Values only
change between keys in the same segment, and otherwise hold.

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

With **Rec** on, a change at the playhead creates a keyframe, and a change at the end of a segment
becomes a transition finishing at that cue, so the element stays where you put it. Several changes at
one cue move together. An empty segment grows to the default transition length.

With Rec off, a change on a keyframe alters only that keyframe, a change elsewhere on an animated
property shifts its whole track, and a change to a property with no keyframes simply sets it.

```ff2-shot crop="timeline" show_code="false"
box = Rect(x=200, y=420, w=240, h=240, name="box")
cue()
box.key(x=200, opacity=0.2, at=0)
box.key(x=1400, opacity=1, at=1.5, ease="ease-in-out")
playhead.go(2, 0.75)
box.select()
```

*The timeline shows the keyframes of the current segment.*

!!! todo "Timeline editing and custom easing"
    Dragging keyframes in the timeline comes with M7. Custom easing curves, idle and looping
    animations are planned later, or never.
