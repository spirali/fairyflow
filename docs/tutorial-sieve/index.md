---
icon: lucide/grid-3x3
---

# Tutorial: the sieve

This tutorial animates the [Sieve of Eratosthenes](https://en.wikipedia.org/wiki/Sieve_of_Eratosthenes),
an old way of finding the prime numbers up to 100: take the smallest number not yet crossed out,
mark it as prime, cross out its multiples, and repeat.

```fairyflow animate show_code="false"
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

The four parts build it up step by step. The point of this tutorial is less the sieve than **when to
type and when to click**. The [first tutorial](../tutorial/index.md) could be done entirely with the
mouse. This one could not: a hundred numbered cells and a few hundred keyframes are no work for a
hand. But neither is everything code: how a cell looks, how long a moment lasts and where the camera
looks are easier to judge on the canvas.

A rule of thumb:

- **Console** when a *rule* decides: how many, which ones, in what order.
- **Editor** when your *eye* decides: colors, sizes, timing, framing.

Whatever you made, either way, is the same kind of element afterwards. The console does not keep
a script that runs again: what a cell of code creates stays in the scene, and you can drag it,
recolor it or retime it like anything you drew.

| Part | Console | Editor |
|---|---|---|
| [1. A hundred numbers](1-grid.md) | copy the cell 100 times and number the copies | design one cell |
| [2. Crossing out](2-sieve.md) | the sieve itself: which cell changes, in which segment | play it back |
| [3. Finishing by hand](3-finish.md) | fade out what is not prime | slow down the first step, zoom in on it |
| [4. Lining up the primes](4-line-up.md) | move each prime to its place in two lines | easing and pace of the move |

Start with a new project:

```bash
fairyflow open sieve
```

As in the first tutorial, each code block is one console cell: paste it, then press Shift+Enter.

**Next:** [a hundred numbers](1-grid.md).
