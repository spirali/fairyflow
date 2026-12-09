---
icon: lucide/variable
---

# Variables

A group can hold named values, **variables**, that expressions inside it read by name. A variable
is a number, a color, a bool, a string or a point, and it can be constant, keyed in the timeline or
bound to an expression of its own. See also the [Variables reference](../reference/variables.md).

```fairyflow
clock = Group(Rect(w=300, h=300, x=0, y=0, fill="#e6e3f3", name="face"),
              Text("{hours:.0f}:00", size=40, name="readout"),
              name="clock", x=200, y=200)
clock.vars.hours = 3
```

## Creating and changing

!!! console

    - `clock.vars.hours = 3` makes a number; the type comes from the value. `True`, `"text"`,
      `(10, 20)` and `ff.color("#f80")` make a bool, a string, a point and a color.
    - `clock.vars.hours.key(6, ease="ease_in_out")` keys it at the playhead, like `el.key(...)`.
    - `clock.vars.double = clock.ref.vars.hours * 2` binds it.
    - `list(clock.vars)`, `"hours" in clock.vars`, `del clock.vars.hours`.
    - `clock.vars.hours.rename("hrs")` renames it and rewrites its readers.
    - `slide.vars.title = "Intro"` holds a value for the whole slide; `project.constants` are the
      read-only [constants](project-files.md#constants) of `project.toml`: numbers, bools, text,
      colors, points and dash patterns, shared by every scene.

!!! editor

    The **Variables** tab of a group, row or column adds, edits (type `=` for an expression),
    renames (double-click the name) and removes variables. The slide's variables are under the **Variables** tab of the
    selected slide: click the slide button at the top of the element tree. A keyed variable has a row in the timeline, where its keys are added,
    moved, eased and deleted like any other.

    ```fairyflow-shot crop="properties" show_code="false"
    clock = Group(Rect(w=300, h=300, x=0, y=0, fill="#e6e3f3", name="face"),
                  Text("{hours:.0f}:00", size=40, name="readout"),
                  name="clock", x=200, y=200)
    clock.vars.hours = 3
    clock.select()
    --- gui
    click tab "Variables"
    mark tab "Variables" 1 "The group's variables"
    ```

## Reading them

Inside the group, a variable is just a name: `hand.rotation = hours * 30`. From outside, go
through the group: `clock.ref.vars.hours`. A variable cannot share a name with a child.

## In text

`{expression}` in a text or code element shows its value, and `{expression:.0f}` or `{n:02}`
formats it. Write `{{` and `}}` for literal braces in text. Braces in code that are not an
expression stay as they are.

When a variable is deleted, what read it keeps the value it had just before, so nothing jumps.
