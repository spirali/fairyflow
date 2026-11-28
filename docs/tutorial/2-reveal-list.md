# 2. A list revealed point by point

Add a second scene and open it:

```python
project.add_scene("why").open()
```

## A column of bullets

A *column* lays out its children top to bottom (a *row* does it left to right), with a gap between
them. Add a bullet and the others make room.

```fairyflow
Text("<text size='72' weight='bold'>Why slides need cues</text>", x=140, y=110)
points = [
    Text("<text size='48'>• Pause where you want</text>"),
    Text("<text size='48'>• Reveal one point at a time</text>"),
    Text("<text size='48'>• Go back without surprises</text>"),
]
bullets = Column(*points, gap=28, x=180, y=300, align="start", name="bullets")
```

## Cues

A *cue* is a point where playback stops and waits for a click. Cues split the scene into
*segments*, and every element lives in a range of segments.

`stagger_births` makes the bullets appear one per segment, adding the cues it needs:

```fairyflow show="cues" hl_lines="8 9"
Text("<text size='72' weight='bold'>Why slides need cues</text>", x=140, y=110)
points = [
    Text("<text size='48'>• Pause where you want</text>"),
    Text("<text size='48'>• Reveal one point at a time</text>"),
    Text("<text size='48'>• Go back without surprises</text>"),
]
bullets = Column(*points, gap=28, x=180, y=300, align="start", name="bullets")
cue()
bullets.children.stagger_births(cues=True)
```

The first `cue()` leaves the heading alone on the first click. The pictures show the slide at
each cue: that is where playback pauses.

The column keeps room for every bullet from the start, so revealing one never shifts the others.
To see the playback, press the Right arrow key on the canvas: Right plays to the next cue, Left
plays back.

## A gentle fade

Elements appear at once by default. To fade a bullet in, select it and press B, or from the
console:

```python
for point in bullets.children:
    playhead.go(point.born)
    point.born_here(fade=0.3)
```

**Next:** [a code slide](3-code-slide.md).
