---
icon: lucide/compass
---

# Philosophy

Use the mouse for simple things and Python for hard things, on the same slides.

## GUI and code, together

To put a text on a slide, type it and drag it to its place. To work with many elements, or to
change them by a rule, use the Python console: make ten boxes with the same gap, or color every
second box red.

You can also write a [Python component](guides/components.md): a function that makes elements from
a parameters. This provides *Abstraction* and *Composability*. Components work together. A component can read another component's output, and arrows can connect to its ports.

In the editor, a component is an element like any other. Its elements are saved in the project and
in the export, so the standalone player needs no Python.

## Everything works in the console

Everything you can do in the GUI, you can also do in the [Python console](guides/console.md).

The console also shows each GUI action as the command it stands for. Drag a box and you see
something like `rect1.move(42, -10)`. This makes it easy to explore: do something with the mouse,
see the command.

## Properties can be expressions

Most properties can be [expressions](guides/expressions.md), so an element can depend on other
elements. For example, a label can stay under a photo:

```python
label.top = photo.ref.bottom + 20
```

In the Properties panel, type `=` and the expression into a field: `=photo.bottom + 20`.

Move the photo and the label moves too. FairyFlow computes expressions again when needed.

## Draw in Krita, compose in FairyFlow

For drawn slides, paint in [Krita](guides/images.md) and build the final slide and animation in
FairyFlow. Each time you save in Krita, the picture on the slide updates.
