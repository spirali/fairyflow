---
icon: lucide/scroll-text
---

# prologue.py and helpers

A `prologue.py` in the project folder defines helpers for that project's console: house-style
constructors, shortcuts, anything you type often.

```python title="prologue.py"
def callout(text, target, gap=20):
    """Adds a yellow label to the right of `target` that follows it when it moves."""
    label = Text(f"<text color='#f5c542' size='36'>{text}</text>")
    label.left = target.right + (gap, 0)
    return label
```

Helpers use the same names as the console (`Text`, `scene`, `sel`, …) and act on the current scene
when you call them:

```ff2 prologue="callout.py"
box = Rect(x=300, y=360, w=420, h=260)
callout("a box", box)
circle = Ellipse(x=300, y=720, w=200, h=200, fill="#56b6c2")
callout("a circle", circle, gap=60)
```

## Approval

A prologue runs Python code, so the editor asks before running it for the first time, and again
whenever the file changes. Approvals are kept on your computer, outside the project, so a project
cannot mark itself as approved.

Edit `prologue.py` in the editor from the gear menu (**Prologue**), the command palette, or
`project.edit_prologue()`. **Save and run** writes it and runs it again in the console without
asking: you wrote it there. A prologue changed anywhere else still asks before it runs; after
editing it elsewhere, run `reload_prologue()` to load your latest changes.

## What a prologue is not

The prologue only adds helpers to the console. It never runs while slides are shown or exported, and
the slides never depend on it: everything a helper creates is ordinary document data.

!!! todo "Save to prologue"
    Turning a console history entry into a named helper in `prologue.py` may come later.
