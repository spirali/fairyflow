# API reference

Every name the console offers, from the same docstrings that `help()` shows in the console and
that code editors show from the type stub. For a guided tour, see the [API tour](../api-tour.md).

## Start here

- [Element constructors](constructors.md): `Rect`, `Text`, `Code`, `Math`, `Image`, `Group` and
  the others: the names that create elements in the current scene.
- [Top-level names](names.md): `scene`, `sel`, `project`, `cue()`, `expr()` and the other names
  every command starts with.
- [Expression language](expressions.md): what an expression can use: names, members, operators
  and functions.
- [ff](ff.md): the expression functions, and the decorators for Python functions and components.

## Scenes and elements

- [Scene](scene.md): the current scene (`scene`) and other scenes from `project.scenes`.
- [Scenes](scenes.md): the project's scenes, in order.
- [Element](element.md): an element of a scene: what constructors return and what element IDs
  name.
- [Collection](collection.md): several elements at once: `sel`, `scene.find(...)` and generator
  results.
- [Part](part.md): a tag or some lines of a text or code element, for expressions and highlights.
- [Node](node.md): `Node` for `Path()`, and `PathNode`, one node of a path or arrow from
  `p.nodes[i]`.
- [Point](point.md): a point in slide pixels, such as `box.center` or `arrow.end`.

## Timeline

- [Segment](segment.md): one span between cues, from `scene.segments`.
- [Segments](segments.md): the segments of a scene, by number or cue name.
- [Playhead](playhead.md): the playhead of the current scene.

## Components and values

- [Components](components.md): a component's generator context `c`, and `params`, `ports` and
  `outputs` of a placed component.
- [Variables and constants](variables.md): group and slide variables and the project's constants.
- [Values](values.md): expressions, gradients, and how a property gets its value.

## Project

- [Project](project.md): the open project: scenes, styles, constants, resolution and external
  editors.
- [Styles](styles.md): the project's styles, as `project.styles`.
- [Style](style.md): one style, such as `project.styles.connector`.
- [Slide](slide.md): the slide's own box.
