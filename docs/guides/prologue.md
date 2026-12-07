---
icon: lucide/scroll-text
---

# prologue.py and helpers

A `prologue.py` in the project folder holds that project's Python code: helpers such as house-style
constructors and shortcuts, [functions](expressions.md#python-functions) for expressions and
[component generators](components.md). Edit it in your own code editor; each save loads it again.

```python title="prologue.py"
from fairyflow import Text

def callout(text, target, gap=20):
    """Adds a yellow label to the right of `target` that follows it when it moves."""
    label = Text(text, size=36, color="#d99a06")
    label.left = target.ref.right + gap
    label.center_y = target.ref.center_y
    return label
```

The names the prologue defines at the top level, such as `callout`, are available in the console:

```fairyflow prologue="callout.py"
box = Rect(x=300, y=360, w=420, h=260)
callout("a box", box)
circle = Ellipse(x=300, y=720, w=200, h=200, fill="#1f9aab")
callout("a circle", circle, gap=60)
```

## Importing console names

The console has its names without any import. Project code imports the ones it uses from `fairyflow`:

```python title="prologue.py"
import fairyflow as ff
from fairyflow import Rect, Text, scene, expr
```

`scene`, `sel`, `project` and the others always mean the current scene, selection and project when
a helper uses them, not those of the moment the file loaded. `import fairyflow as ff` gives the
decorators and types, such as `@ff.component`, `@ff.function`, `ff.range` and `ff.Color`.

A name used without its import stops the load, and the error shows the line to add:

```text
NameError: name 'Rect' is not defined. Add: from fairyflow import Rect
```

## Trusting a project

Project code runs Python, so the editor asks before it runs code from a folder you have not
trusted. Nothing in the project runs before you answer. If you decline, the slides still open,
play and export from what is stored in them; **Trust project code** in the command palette runs the
code later.

Trust is for the folder. While the editor is open, saves, new files and changes made by other tools
load without a question. If the project's Python files changed while the editor was closed (after a
`git pull`, say), the next open asks again and lists what was added, changed or removed. A copy of
the folder, or the folder moved elsewhere, is asked about anew. Trust is recorded on your computer,
outside the project, so a project cannot mark itself as trusted.

**Stop trusting project code**, in the command palette and in the prologue editor, ends it: what is
already loaded stays until the editor restarts, nothing reloads, and the next open asks again.

## Saving and reloading

Saving any of the project's Python files loads the code again. The components on the open slide
whose generator now makes something else are rebuilt as one undo step, and bindings that call your
functions show the new results. The console notes it: `Reloaded components/stack.py`. A save made
while a command runs or the slides play is loaded once that ends.

If the new code fails, with a syntax error, an exception or an attempt to change the slides while
loading, nothing changes: the functions and generators of the last load that worked stay in use.
The console shows the error with its file and line, and the prologue button carries a red mark
until a load works again.

Loading code defines things; it cannot change slides. Names you typed into the console stay.
`reload_prologue()` loads the code by hand, and trusts the project if needed.

You can also edit `prologue.py` inside the editor, with the prologue button in the top bar, the
command palette or `project.edit_prologue()`. Saving there is a save like any other.

## Several files

Put code in more files as it grows, and import them by their path from the project folder:

```python title="components/stack.py"
import fairyflow as ff
from fairyflow import Rect

@ff.component
def stack(c, n: int = 3, gap: float = 10):
    h = (c.h - gap * (n - 1)) / n
    for i in range(n):
        c.add(Rect(w=c.w, h=h, name=f"cell{i}"), at=(0, i * (h + gap)))
```

```python title="prologue.py"
from components.stack import stack
```

Every load imports the project's modules afresh, so no module keeps an old version. Installed
libraries are imported as usual and are not reloaded. Python files in hidden folders, virtual
environments, `__pycache__` and `node_modules`, and links to files outside the project, are not
part of the project's code: they are neither watched nor covered by trust.

A project file or folder with the name of an installed module, such as `random.py` in the project
folder, takes its place for the project's code. The editor warns about it at each load.

## Your code editor

Code editors that read Python type information complete the `fairyflow` names, show their parameters and
documentation, and mark a misspelled parameter. For editors that use Pyright (VS Code, Neovim, Zed,
Helix), run this once, or choose **Set up code editor** in the command palette:

```python
project.setup_code_editor()
```

It writes `pyrightconfig.json` in the project, which says where the `fairyflow` package is on this
computer, and changes nothing else. PyCharm needs no file: give it the Python environment the
editor is installed in. Annotate a generator's first parameter as `c: ff.GenContext` to complete
`c.w`, `c.add()` and `c.port()`.

To jump from the editor to your code, name your code editor for Python files in `project.toml`:

```toml
[editors]
py = "code -g {file}:{line}"
```

`{file}` and `{line}` are replaced; see [Project files](project-files.md#programs-for-files). Error
messages then link to their lines, and a component's **Edit code** button opens its generator.

## What a prologue is not

Plain helpers never run while slides are shown or exported, and the slides never depend on them:
everything a helper creates is ordinary document data.

The exception is a function registered with `@ff.function` (see [Python functions](expressions.md#python-functions)).
Registered functions run while you edit and when the editor prepares to play, never during
playback: Play and Present first run each one over the whole scene and play from those results.
[Export](export.md#python-functions) does the same and stores the results, so a package plays
without Python.
Registering a function in the console works too, but the editor tells you it is lost when it
restarts; put it in `prologue.py` to keep it.

A generator registered with `@ff.component` (see [Programmable components](components.md)) runs
only while you edit, to build a component's children: they are stored with the component, so
playback, the player and export never run it either, and a project opens correctly without it.

!!! todo "Save to prologue"
    Turning a console history entry into a named helper in `prologue.py` may come later.
