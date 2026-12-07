---
icon: lucide/terminal
---

# The console

The console edits the document with Python. It is a manipulation language: commands change the
slides, and nothing you type is stored as part of them.

```fairyflow-shot typed="scene.find(lambda e: e.x > 900).move(0, 120)" crop="canvas" show_code="false"
for i in range(6):
    Rect(x=160 + i * 280, y=360, w=220, h=220, corner_radius=16)
```

*While you type, the elements the command would affect glow on the canvas.*

## Cells

The input is a multi-line cell, which can hold any number of statements. **Shift+Enter** runs it,
and a run is one undo step however much it changed. A cell that fails or is interrupted changes
nothing at all.

```python
scene.find(lambda e: e.x > 960).move(200, 0)
for i in range(10):
    Rect(x=100 + i * 150, y=200, w=100, h=100)
rect3.w = 400
sel.delete()
print(len(scene.elements))
```

To see a value, print it. The log shows what each run changed, such as `✓ created 10 elements`.

| Key | Action |
|---|---|
| Enter | New line |
| Shift+Enter or Run | Run the cell and clear it |
| Ctrl+Enter | Run the cell and keep it |
| Tab | Complete IDs, names and members |
| Ctrl+C or Stop | Interrupt the running command |
| Ctrl+R | Search this scene's cells. Enter puts one in the input without running it |
| Up | On an empty cell, step back through earlier cells |

## Names

Every command starts with these names:

| Name | What it is |
|---|---|
| `scene` | The current scene |
| `sel` | The canvas selection |
| `project` | The open project |
| `slide` | The slide's own box, for expressions |
| `playhead` | Where the current scene is shown |
| `cue()`, `grid()` | Add a cue, copy an element into a grid |
| `Collection(…)` | Several elements as one, to set a member on all of them |
| `undo()`, `redo()` | Step the undo history, as Ctrl+Z and Ctrl+Shift+Z do |
| `reload_prologue()` | Load the project's code again, trusting it if needed |
| `Rect`, `Text`, … | Element constructors |
| `rect3`, `title`, … | Every element ID and name of the current scene |

`scene.find(predicate)` searches the top-level elements, and `scene.find(predicate, deep=True)`
also searches inside groups, rows and columns. `scene.all_elements` and `group.descendants` list nested
elements too:

```python
texts = scene.find(lambda e: e.kind == "text", deep=True)
texts.color = "#1f2330"
```

Element IDs and names become names from the next command on. Within one cell, use the value a
constructor returns. See the [API reference](../reference/index.md) for everything else.

## Dry run

While you type, the elements a command would affect glow on the canvas. Only the console's own
language runs during typing; your own functions (from `prologue.py`, for example) run when you
press Shift+Enter.

## Echo

Edits you make with the mouse appear in the log as the equivalent command, marked with `#`, such as
`# rect3.move(42, -10)`. Copy them into a loop or a helper. Clicking an element on the canvas selects it, even while
you are typing. Hold Ctrl and click to insert its ID at the cursor instead; the cursor becomes a
crosshair while Ctrl is held with the prompt focused.

## Selection both ways

`sel` is what you selected with the mouse, and setting a member on it applies to every selected
element. `select()` sets the selection from code, so you can drag the result straight away:

```python
sel.x = 10                                # every selected element
sel[0].fill = "red"                       # just one of them
scene.find(lambda e: e.y > 500).select()
```

## History

Commands that ran are stored per scene in `.history/` in the project, so a selector written
yesterday is a Ctrl+R away. Mouse edits and failed commands are not stored. Nothing is ever run from
the history. Whether to keep `.history/` in git is up to you.

## Errors

A failed command shows its error and changes nothing. Every function and property checks its
arguments before doing anything, and says which one is wrong and what it expected:

```python
Rect(w="abc")
# TypeError: Rect(): w must be a number, got 'abc' (str)
box.opacity = 2
# ValueError: rect1.opacity: must be between 0 and 1, got 2
```

Python's own errors, such as a misspelled argument, keep their usual form:

```python
Rect(colour="red")
# TypeError: SceneRef.Rect() got an unexpected keyword argument 'colour'
```

### What changed in this version

- A value the document refuses (a weight outside 1 to 1000, a head style that does not exist,
  `None` for a font, an automatic size on a rectangle or ellipse) gives the same message from the
  console and from the Properties panel, starting with the member's name: `weight: must be a whole
  number from 1 to 1000`. It no longer starts with the element's name.
- The built-in functions (`round`, `mix`, `clamp`, `min`, `max`, `sin`, `normalize`, `distance`,
  `polar`, `rotate`, `lerp` and the rest) give the same results as in a bound expression: results
  are computed by `libm`, non-finite results raise the same error as in expressions, `min` and
  `max` accept the same argument counts, and `mix` works on plain values.
- Numbers print without a trailing `.0`.
- Undo is offered after a command only when it removed something it did not name, such as the
  bindings of the children of a group that became a row.
