---
icon: lucide/grid-3x3
---

# 2. Crossing out

This part is all console. The sieve is a rule: which cells change, in what order. Writing it down
in Python takes about fifteen lines; clicking it would take a few hundred keyframes.

## One click per prime

The sieve goes prime by prime: 2, 3, 5 and 7. Give each its own segment, so that each click while
presenting runs one round, and add one more segment for the end:

```python
for _ in range(5):
    cue()
```

That makes six segments. Segment 1 shows the plain grid, segments 2 to 5 are the rounds for 2, 3,
5 and 7, and segment 6 is the end.

Making the segments first and filling them afterwards keeps things simple: every keyframe below
names its segment, wherever the playhead happens to be.

## Painting one cell

A cell changes color by two keyframes on its box: one holding the color it has, one with the new
color 0.3 seconds later.

```python
GREEN, RED = "#2fa865", "#d94452"

def paint(n, color, segment, at):
    box = scene[f"n{n}.box"]
    box.key("fill", segment=segment, at=at)
    box.key(fill=color, segment=segment, at=at + 0.3)
```

- `scene["n37.box"]` is the element called `box` inside the cell called `n37`. The names from
  part 1 pay off here.
- `box.key("fill", …)`, a property name with no value, keys the fill the box has at that moment,
  so the change starts from whatever color you gave the cell.
- Outside its keys, a property holds: the cell stays red in every later segment.

Try it on one cell, then undo:

```python
paint(4, RED, 2, at=0)
```

## The rounds

In each round, after a short beat, the prime turns green, then its multiples turn red one after
another. Starting from `p * p` is enough: smaller multiples, such as 2 × 5 for the prime 5, were
crossed out in an earlier round. The set `crossed` remembers which cells are already red, so no cell
is painted twice and the red wave never pauses on a cell that does not change.

```python
crossed = set()
for segment, p in enumerate([2, 3, 5, 7], start=2):
    paint(p, GREEN, segment, at=0.3)
    t = 0.9
    for m in range(p * p, 101, p):
        if m not in crossed:
            paint(m, RED, segment, at=t)
            crossed.add(m)
            t += 0.08
```

## The rest are prime

After 7, the next number not crossed out is 11, and 11 × 11 is more than 100. So every number
still standing is a prime: in the last segment, all of them turn green at once.

```python
for n in range(11, 101):
    if n not in crossed:
        paint(n, GREEN, 6, at=0)
```

## All of it

Here are the steps together, with part 1 above them. The pictures show the slide at each cue:

```fairyflow show="cues" hl_lines="11-33"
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
```

## Look at what it made

Back in the editor, nothing about these keyframes is special:

- Press Right on the canvas to play to the next cue, and Left to go back.
- Click a cell, say `n12`: the timeline shows its two fill keys in segment 2. Drag one, and only
  that cell changes.
- The scene list's thumbnails and Present show the same thing.

If you want different timing, you have two choices. Change `0.9` or `0.08` in the code, undo the
loop (each console run is one undo step) and run it again. Or keep the keys and adjust them in
the timeline, which is what the next part does for the first round.

**Next:** [finishing by hand](3-finish.md).
