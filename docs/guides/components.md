---
icon: lucide/puzzle
---

# Programmable components

**Reference:** [`Component()`](../reference/constructors.md#fairyflow.Component)

A **component** is an element whose children a Python function builds from parameters and a box.
Use one for something you would otherwise build by hand again and again: a stack of labelled
cells, a bar chart, a row of icons. Change a parameter or resize the box and the children are
rebuilt for you. The [Components reference](../reference/components.md) lists everything a
generator's `c` and a placed component offer.

What the function makes is **stored with the component**. The slide renders, plays and
[exports](export.md#components) without Python, and a project opens correctly even when the
function is gone.

## Writing a generator

A generator is a function registered with `@ff.component` in `prologue.py`, or in a module it
imports (see [Several files](prologue.md#several-files)). Its first argument,
`c`, is the box and the place to hand elements over. The other arguments are the parameters, each
with a type hint and a default:

```python title="prologue.py"
from typing import Annotated

import fairyflow as ff
from fairyflow import Rect, Text

@ff.component
def stack(c, items: list[str] = ["a", "b"], gap: Annotated[float, ff.range(0, 80)] = 10.0):
    y = 0
    for i, item in enumerate(items):
        c.add(Rect(w=c.w, h=40, name=f"cell{i}"), at=(0, y))
        c.add(Text(item, name=f"label{i}"), center=(c.w / 2, y + 20))
        y += 40 + gap
```

| Type hint | Parameter |
|---|---|
| `float`, `int` | a number; `Annotated[float, ff.range(lo, hi)]` limits it |
| `bool`, `str` | a switch, a piece of text |
| `ff.Color`, `ff.Point` | a color, a point |
| `list[T]` | a list of one of the above (constant: it cannot be keyed or bound) |
| `Literal["a", "b"]` | a choice among strings: a dropdown, see [Choice parameters](#choice-parameters) |

A parameter without a hint or a default is refused, naming it.

Inside a generator you can create anything the console creates, and measure text with the
project's fonts: `c.measure("Hello", size=40)` gives `(w, h)`, and also takes `style`, `font`,
`weight` and `italic`. Only elements you pass to `c.add(element, at=(x, y))` or
`c.add(element, center=(x, y))` become part of the output. Give elements names: a child keeps its
identity from one generation to the next by its name, so arrows
and expressions that point at `cell1` keep pointing at it. Unnamed ones are called `rect1`,
`rect2`… in creation order.

A generator works from its parameters and the box alone. It cannot read the project or other
elements, and it cannot create a component.

## Placing and changing a component

```python
s = Component(stack, x=200, y=200, w=300, h=400, items=["a", "b", "c"], name="s")
s.params.gap = 24                       # one undo step: the parameter and the new children
s.params.update(gap=30, items=["x"])    # several at once
s.size = (400, 300)                     # resizing the box regenerates too
```

The same works from the command palette (**Component**) and by dragging the resize handles.
Moving, rotating, scaling, fading and the lifetime belong to the component itself and never run
the generator. A value of the wrong type, or outside the declared range, is refused and changes
nothing; so is a generator that raises, with its traceback.

## The inside is locked

The children are output, not something to edit. Moving, deleting, restyling, renaming, keying or
binding a child is refused with *the inside of component `s` changes only through its
parameters*, from the canvas, the panel and the console alike.

You can still **read** the inside. Arrows and expressions attach to children by name, and a
component's parameters and ports can be read too:

```python
note.x = s.ref.cell1.right + 20
Arrow((0, 0), (10, 10), name="link").end = s.ref.cell1.left_center
```

When a regeneration would remove a child that something refers to, you are told what would break
and asked first. In the console that is `this would break 1 reference: …; pass force=True to
apply`, and `s.params.update(items=["x"], force=True)` goes ahead.

## Ports

A generator can name points of its output with `c.port("input", at=(0, 25))` or
`c.port("output", child=box, anchor="right")`. Read them with `s.ports.input` (a point on the
slide, which follows the component) and bind to them with `s.ports.output.ref`.

## Choice parameters

Declare a parameter as a `typing.Literal` of strings to give it a fixed list of values:

```python
from typing import Literal

@ff.component
def qubit(c, axis: Literal["", "x", "y", "z", "h"] = "", angle: float = 0.0): ...
```

The Parameters tab shows a dropdown (the empty string reads as "(none)"). Every entry point
refuses a value outside the list: `q.params.axis = "diag"` fails with `parameter axis: 'diag' is
not one of , x, y, z, h` and changes nothing. A choice parameter can be keyed, and the value
switches at the key's frame without blending. `q.params.axis.choices` lists the values.

The choices are stored with the component, so the dropdown still works when the generator is
missing. If the generator later drops a value that is stored (`axis = 'h'`), the component is
marked stale with `choice no longer allowed: axis = 'h'` and cannot be updated until you pick
another value. An expression that gives a value outside the list keeps the last valid output at
those frames, and the editor warns once.

## Outputs

A generator can report values next to its children, with `c.output(name, value)`: a number, a
switch, text or a color.

```python
@ff.component
def gate(c, angle: float = 90.0):
    c.add(Rect(w=60, h=60, name="box"), at=(0, 0))
    c.output("theta", angle)
```

They are stored with the component, like its children and ports. Read them as `s.outputs.theta`
in the console and as `s.outputs.theta` in any expression (`label.x = expr("s.outputs.theta")`).
The panel lists them read-only after the parameters. `outputs` is read-only: the generator reports
them. A regeneration that stops reporting an output something reads asks first, as for a removed
port, and a component that reads another's output is regenerated after it, in the same step.
Outputs stay readable when the generator is missing.

## Chaining segments

`s.outputs.previous.theta` is the value `theta` had at the last frame of the segment before, and
`s.outputs.at_end(2).theta` (or `at_end("cue-name")`) at the end of another one; segments count
from 1 here, as for keys. Where there is no earlier segment, or the component did not exist
there, there is nothing to read.

A parameter's **carry** puts such a reading on top of its own value and keys. Where the carry has
something to read it wins; elsewhere the parameter's own value stands:

```python
q.params.theta.carry = expr("self.outputs.previous.theta")   # start where the last gate ended
q.params.theta.carry = None                                    # the own value and keys remain
```

In the panel, the name menu offers **Carry from previous segment…** for a parameter that has an
output of the same name. For a row of gates, give each segment's turn as keys and carry the
angle, and the whole chain follows when you change the first turn: components linked this way are
regenerated segment by segment, in one undo step. A component cannot read its own output at the
same moment, two components cannot read each other's at the same moment, and a carry from the
end of a segment the component is itself alive in is refused as a cycle.

## When the generator is missing

If the project's code no longer registers the generator, or has not run because the project is not
trusted or its first load failed, the slides stay as they were saved. The component's parameters and size are locked, with a note saying why;
moving, fading and the lifetime still work. Registering the generator again unlocks it with no
other change.

## When the code changes

Saving a Python file of a [trusted project](prologue.md#trusting-a-project) loads the code again,
and rebuilds the components that use a changed generator in the open scene as one undo step; other
scenes are updated when you open them. If the new code fails to load, the last version that loaded
stays in use and nothing changes. A generator that fails keeps its component's output as it was,
and the notice links to the failing line. `s.regenerate()` runs the current code for one component.

**Edit code**, under the parameters in the component's **Parameters** tab, opens the file that defines its
generator at the `def` line, in the [program for Python files](project-files.md#programs-for-files).
It is unavailable, with the reason, while the generator is not registered or was defined in the
console.

If the code changed while the editor was closed, nothing changes by itself. When you open a scene,
the editor compares each component with what its generator makes now, in the background. A
component that differs gets a notice in the panel, with **Update** (`s.regenerate()`) and **Keep**,
and a note offers **Update all** (`ff.update_stale()`). Keeping leaves the scene file exactly as it
was. `s.stale` says why a component is marked: `"code changed"`, or `"not pure"` when two runs with
the same parameters gave different children (a generator that reads the clock or unseeded
randomness). `ff.stale()` lists the marked components of the open scene. An export takes them as
they are stored and says so in its report.

## Parameters over time

A number, switch, text, color or point parameter can be keyed and bound like a variable, and so can
the box.

!!! console

    ```python
    s.params.gap.key(40, at=1)               # keyed: from its value now to 40 at one second
    s.params.gap = expr("slider.x / 10")    # bound: follows the slider
    s.w = expr("slide.w / 2")
    ```

!!! editor

    Select a component and its panel opens on the **Parameters** tab: one row per parameter, in
    the order the generator declares them, with a list editor (one item per line) for lists. Edits
    are echoed as console commands. Clicking a parameter's name opens the same menu as a
    variable's: add or remove the key under the playhead, set or edit an expression, or unbind.
    The glyph before the name shows where the value comes from, as in the other tabs.

The generator then runs for each frame where its inputs differ (30 per second), and what it made
is stored with the component: changing numbers blend between frames, and a change of structure
(another number of children, other text) switches at that frame. Playing, presenting and exporting
read that, so they never run Python. A part that exists only at some moments, such as `cell4` when
a keyed count steps from 3 to 5, can still be referred to: what refers to it is not drawn while the
part is missing, and the editor warns once. A parameter bound to the component's own children
would depend on itself and is refused. Without the generator, an edit that would change a bound
parameter (moving the slider above) is refused, naming the component.

## Copying

Copying a component copies its generator name, parameters, ports, outputs and children, so a copy keeps
working in a project that does not have the generator.
