---
icon: lucide/grid-3x3
---

# 3. Finishing by hand

The animation works, but the first round goes by too fast to follow: the viewer should watch 2
cross out 4, 6 and 8 before the wave takes off. How slow is slow enough, and how close the camera
should get, are things to judge while watching, so this part is mostly the editor. Each step
shows the command the editor echoes, for reference.

## A slower first round

Retiming a segment stretches all its keys in proportion, so the wave keeps its shape and only
slows down.

!!! editor

    Press PgDn until the playhead is in segment 2. In the timeline header, **Duration** says
    how long the segment lasts, about 5 s. Type `8` and press Enter. Press Space to watch it,
    and try other lengths until it feels right.

!!! console

    ```python
    scene.segments[1].duration = 8     # segment 2: the list counts from 0
    ```

## A moment before it starts

Give the viewer a second to look at the grid before 2 turns green.

!!! editor

    Press Home to put the playhead at the start of segment 2. In the timeline header, set the wait
    amount to 1 s and press **Wait** (the hourglass). Every key in the segment moves 1 s later.

!!! console

    ```python
    scene.insert_time(1, segment=2, at=0)
    ```

## Zoom in on the first round

The slide camera zooms the whole slide. Here it moves in on the left half of the grid during the
pause, stays there while 4, 6, 8 and 10 are crossed out, and moves back out as the wave goes on.

!!! editor

    1. Click the slide button at the top of the **Elements** tree. The panel shows the
       **Camera** tab.
    2. Turn on **Rec** in the timeline header, so every change becomes a keyframe.
    3. Put the playhead at 0.8 s in segment 2 and set **zoom** to 2. Press Z for the flat view:
       the camera is a frame on the slide. Drag its border until it covers the left half of the
       grid, with the title's start in view. Press Z again to see it as played.
    4. Put the playhead at 0 s and set **zoom** to 1 and **focus** to the middle of the slide,
       960, 540. The camera now moves in during the pause.
    5. At 3.3 s, when 10 has turned red, right-click the **zoom** track and choose **Hold
       previous value here**; do the same on the **focus** track.
    6. At 4.3 s, set **zoom** to 1 and **focus** to 960, 540 again.

    Press Space to watch, and drag the keys in the timeline until the moves feel right.

!!! console

    ```python
    scene.key(zoom=1, focus=(960, 540), segment=2, at=0)
    scene.key(zoom=2, focus=(520, 480), segment=2, at=0.8)
    scene.key(zoom=2, focus=(520, 480), segment=2, at=3.3)
    scene.key(zoom=1, focus=(960, 540), segment=2, at=4.3)
    ```

Here the console is shorter, but it asks you to know that `(520, 480)` frames the left half of the
grid. In the editor you find that point by looking. Keyed together, zoom and focus move as one,
so the camera heads straight for its target; see [Zoom](../guides/zoom.md).

## Only the primes remain

At the end, everything that is not prime fades away. Picking those 75 cells by hand would be
tedious and easy to get wrong, so this is the console again. Python can tell which numbers are
prime, and `scene.pick()` gathers their cells by name:

```python
def is_prime(n):
    return n > 1 and all(n % d for d in range(2, n))

others = scene.pick(*[f"n{n}" for n in range(1, 101) if not is_prime(n)])
others.key(opacity=1, segment=6, at=0.8)
others.key(opacity=0, segment=6, at=1.4)
```

`others` is a collection, and `key()` on a collection keys every element in it. Cell 1 goes too:
it is not a prime.

Then select one of the cells that fade: the timeline shows their opacity keys. Drag them later if
the green should stay on screen longer before the others go.

**Next:** [lining up the primes](4-line-up.md).
