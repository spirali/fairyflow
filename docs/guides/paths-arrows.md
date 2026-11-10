---
icon: lucide/spline
---

# Paths and arrows

!!! todo "Planned for M6"
    This page describes features that are not built yet. The outline shows what is intended, and the
    examples are illustrations, not working commands.

Arrows that point at things are one of the main reasons ff2 exists, together with code slides.

## Bézier paths

Paths with standard node editing on the canvas:

- add and delete nodes;
- drag nodes and their handles;
- switch a node between smooth and corner;
- animate individual control points with keyframes, so a shape can move smoothly.

```python
wave = Path("M 100 500 C 400 200, 700 800, 1000 500")
wave.node(1).key(y=300, at=1)
```

## Arrows

An arrow is a Bézier body with configurable heads (style, size, one or both ends). Its endpoints
can be attached by relations, so the arrow follows what it points at:

```python
arrow1 = Arrow(start=(200, 800), end=(900, 400))
arrow1.end = code1.tag("ret").right + (10, 0)
```

## Tools

The arrow and path (pen) tools in the toolbar become available, with endpoint attachment by
dragging an end onto an anchor.

!!! todo "Path morphing"
    Morphing between unrelated paths with different node counts is undecided: later or never.
