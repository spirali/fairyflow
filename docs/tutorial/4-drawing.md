---
icon: lucide/brush
---

# 4. A drawing

```python
project.add_scene("drawing").open()
```

## Draw in Krita

!!! console

    ```python
    fairy = Drawing("fairy")
    ```

!!! editor

    Click **New drawing** in the toolbar and name it `fairy`.

FairyFlow creates an empty `assets/fairy.kra`, places it in the middle of the slide and opens it in
Krita. Paint, press Ctrl+S in Krita, and the slide updates. Double-click the drawing later to edit
it again.

## Place and animate it

Here the drawing is already painted (the documentation uses a sample file in place of Krita):

```fairyflow
Text("Drawn in Krita", size=72, weight="bold", x=140, y=110)
fairy = Image("assets/fairy.kra", x=760, y=360, w=400, name="fairy")
```

A drawing is an ordinary image element: it moves, appears and animates like anything else. Make
it fly in on the next click:

```fairyflow animate hl_lines="3 4 5"
Text("Drawn in Krita", size=72, weight="bold", x=140, y=110)
fairy = Image("assets/fairy.kra", x=760, y=360, w=400, name="fairy")
cue()
fairy.key(x=-500, opacity=0, at=0)
fairy.key(x=760, opacity=1, at=1, ease="ease-out")
```

`key()` sets keyframes within the current segment: at 0 s the fairy is off the slide and
invisible, at 1 s it is in place. Press play, or use Next and Back, to watch it.

## That's the talk

Four scenes: a title, a list revealed point by point, a code slide and a drawing. The scene list
on the left shows them in order. Drag to reorder them, and press Space on the canvas to play a
segment.

Read on:

- [Tutorial: the sieve](../tutorial-sieve/index.md): a hundred elements, made with the console
  and finished in the editor.
- [Concepts](../concepts.md): how scenes, segments, lifetimes and keyframes fit together.
- [API tour](../api-tour.md): more of the console by task.
- [Images and drawings](../guides/images.md): external editors, reloading and file formats.
