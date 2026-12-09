---
icon: lucide/grid-3x3
---

# 4. Lining up the primes

The sieve is done and only the 25 primes are left, scattered over the grid. One more click brings
them together, one after another, in two neat lines. This is the console again: where each prime
goes follows from a rule, its place in the list of primes.

## One more click

The line-up gets its own segment, so that presenting it takes its own click. Put the playhead at
the end of the last segment and add a cue there:

```python
playhead.go(6, scene.segments[5].duration)   # the end of segment 6
cue()
```

In the editor, the same place is PgDn until segment 6, then End. A cue at the end of a segment
adds an empty segment 7 after it.

## Where each prime goes

The primes are 13 to a line, in two lines. A cell with its gap is 88 pixels wide, so a full line
is `13 * 88 - 12` = 1132 pixels wide, and starts at `(1920 - 1132) / 2` = 394 to be centered.
For the prime at position `i` in the list:

- its column is `i % 13`, so its x is `394 + (i % 13) * 88`;
- its line is `i // 13`, so its y is `520 + (i // 13) * 100`.

One line of 25 would need 2188 pixels, more than the slide is wide; that is why there are two.

## Moving them one by one

Moving is the same pattern as painting in part 2: one key holding where the cell is, one key with
where it goes. Starting each prime 0.15 s after the one before makes them leave one by one:

```python
primes = [n for n in range(2, 101) if is_prime(n)]
for i, n in enumerate(primes):
    cell = scene[f"n{n}"]
    x, y = 394 + (i % 13) * 88, 520 + (i // 13) * 100
    cell.key("x", "y", segment=7, at=i * 0.15)
    cell.key(x=x, y=y, segment=7, at=i * 0.15 + 0.6)
```

`is_prime` is the function from part 3; the console still knows it. `cell.key("x", "y", …)` keys
both coordinates where the cell is at that moment, so each prime starts from its place in the
grid. The cells that faded out are still there, invisible, so the primes simply pass over them.

Why keys, and not a `Row()` that lines the primes up by itself? Moving an element into a row is a
change of structure: it happens at once, and the row's reflow cannot be animated yet. Keys on
`x` and `y` move each cell smoothly and leave the tree as it is.

## How they move, by eye

Each prime now has keys on `x` and `y` in segment 7. Press Space to watch, then adjust the motion
in the timeline:

- **Easing.** Select a few primes on the canvas, drag a rectangle across their keys in the
  timeline, right-click one and choose **Ease** › **ease-out**: they arrive gently. The choice
  applies to every selected key.
- **Pace.** With keys selected, Alt-drag the bar at the right end of the selection to stretch the
  stagger, or type a new **Duration** for the whole segment.

The console does the same for all 25 at once:

```python
cells = scene.pick(*[f"n{n}" for n in primes])
cells.ease_keys("ease-out", "x", "y", segment=7)
cells.stretch_keys(1.5, about=0, segment=7)   # 50% slower, from the segment start
```

!!! warning "Moving a cell that is animated"
    Dragging an animated cell with the playhead between its keys shifts its whole `x` and `y`
    tracks, so its place in the grid moves too. To change only where a prime ends, select it,
    press `]` until the playhead is on its last key, and drag it there: a change on a keyframe
    alters only that keyframe. To move all of them, change `394` and `520` in the code, undo, and
    run it again.

## The whole scene

Everything from the four parts, as one cell:

```fairyflow animate
title = Text("Sieve of Eratosthenes", size=72, weight="bold", x=86, y=230, name="title")

box = Rect(w=76, h=76, fill="#e6e3f3", corner_radius=12, name="box")
label = Text("1", size=32, name="label")
label.center = box.ref.center
cells = grid(Group(box, label), cols=20, rows=5, gap=12, at=(86, 400))
for n, cell in enumerate(cells, start=1):
    cell.name = f"n{n}"
    cell.label.markup = str(n)

GREEN, RED = "#2fa865", "#d94452"

def paint(n, color, segment, at):
    box = scene[f"n{n}.box"]
    box.key("fill", segment=segment, at=at)
    box.key(fill=color, segment=segment, at=at + 0.3)

for _ in range(5):
    cue()

crossed = set()
for segment, p in enumerate([2, 3, 5, 7], start=2):
    paint(p, GREEN, segment, at=0.3)
    t = 0.9
    for m in range(p * p, 101, p):
        if m not in crossed:
            paint(m, RED, segment, at=t)
            crossed.add(m)
            t += 0.08

for n in range(11, 101):
    if n not in crossed:
        paint(n, GREEN, 6, at=0)

scene.segments[1].duration = 8
scene.insert_time(1, segment=2, at=0)
scene.key(zoom=1, focus=(960, 540), segment=2, at=0)
scene.key(zoom=2, focus=(520, 480), segment=2, at=0.8)
scene.key(zoom=2, focus=(520, 480), segment=2, at=3.3)
scene.key(zoom=1, focus=(960, 540), segment=2, at=4.3)

def is_prime(n):
    return n > 1 and all(n % d for d in range(2, n))

others = scene.pick(*[f"n{n}" for n in range(1, 101) if not is_prime(n)])
others.key(opacity=1, segment=6, at=0.8)
others.key(opacity=0, segment=6, at=1.4)

playhead.go(6, scene.segments[5].duration)
cue()

primes = [n for n in range(2, 101) if is_prime(n)]
for i, n in enumerate(primes):
    cell = scene[f"n{n}"]
    x, y = 394 + (i % 13) * 88, 520 + (i // 13) * 100
    cell.key("x", "y", segment=7, at=i * 0.15)
    cell.key(x=x, y=y, segment=7, at=i * 0.15 + 0.6)
```

In your project, of course, it was never one cell. Some of it was code and some of it was
dragging, and the scene does not remember which. That is the point: use whichever is quicker
for the step at hand.

Read on:

- [Layout commands](../guides/layout.md): grids, aligning and distributing.
- [Animation](../guides/animation.md): keyframes, the timeline and record mode.
- [Zoom](../guides/zoom.md): zoom groups and the slide camera.
- [The console](../guides/console.md): names, selection and history.
