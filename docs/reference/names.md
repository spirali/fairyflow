# Top-level names

The names every command starts with besides the [constructors](constructors.md). Every element
ID (`rect3`) and name (`title`) of the current scene is a top-level name too, for its
[`Element`][fairyflow.Element].

Documented on other pages:

- `ff`: the expression functions and the decorators for Python functions and components, such as
  `ff.sin()` and `@ff.component`. Project code writes `import fairyflow as ff`. See [ff](ff.md).
- [`Node`][fairyflow.Node]: a node for `Path()`.
- [`Collection`][fairyflow.Collection]: `Collection(elements)` builds a collection from an
  iterable of elements and collections, such as
  `Collection(e for e in scene.all_elements if e.kind == "text")`, so a member can be set on all
  of them at once.
- [`Gradient`][fairyflow.Gradient]: the type of what `gradient()` makes.

::: fairyflow
    options:
      show_root_heading: false
      members:
        - scene
        - sel
        - project
        - slide
        - playhead
        - fill
        - cue
        - paste
        - expr
        - rel
        - gradient
        - grid
        - export_package
        - export_pdf
        - ExportError
        - undo
        - redo
        - reload_prologue
