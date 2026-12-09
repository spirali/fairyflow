---
icon: lucide/grid-3x3
---

# 1. A hundred numbers

## One cell, by eye

Start with a single cell: a rounded square with a number in the middle. Its size, color and font
are a matter of taste, so this is a good place for the mouse. The console box does the same in
code.

!!! console

    ```fairyflow
    box = Rect(x=86, y=400, w=76, h=76, fill="#e6e3f3", corner_radius=12, name="box")
    label = Text("1", size=32, name="label")
    label.center = box.ref.center
    cell = Group(box, label)
    ```

    `label.center = box.ref.center` binds the label to the middle of the square, so a two-digit
    number stays centered too.

!!! editor

    1. Pick the rectangle tool (R) and draw a small square. Shift keeps it square.
    2. In the Properties panel, set its size to 76 × 76, a light fill and a corner radius of 12.
    3. Pick the text tool (T), click inside the square and type `1`.
    4. Select both, and in the strip at the top of the Properties panel align them by **center**
       and by **middle**.
    5. Press F2 on the square to name it `box`, and on the text to name it `label`.
    6. Select both again and click **Group** in the toolbar.

Try a few colors and sizes before going on. Every copy in the next step will look like this
one.

The names matter: inside a group, `box` and `label` can be reached by name, so the code later can
say "the box of cell 37" instead of "the first child of cell 37".

## A hundred copies, by rule

The editor can copy a cell into a grid: select the group, open **Arrange in grid…** from the Ctrl+G
menu, and it makes the copies. But each copy would still say `1`, and typing 99 numbers is exactly
the kind of work to hand to the console.

Undo the editor's grid if you made one, keep the single cell selected, and run:

```fairyflow hl_lines="5 6 7 8"
box = Rect(w=76, h=76, fill="#e6e3f3", corner_radius=12, name="box")
label = Text("1", size=32, name="label")
label.center = box.ref.center

cells = grid(Group(box, label), cols=20, rows=5, gap=12, at=(86, 400))
for n, cell in enumerate(cells, start=1):
    cell.name = f"n{n}"
    cell.label.markup = str(n)
```

The first three lines only make the pictures on this page. In your project the cell already
exists: write `grid(cell, …)` if you made it in the console, or `grid(sel[0], …)` if you drew it
(`sel` is what is selected on the canvas).

- `grid()` copies the cell into 20 columns and 5 rows, 12 pixels apart, starting at `(86, 400)`.
  It returns the cells in reading order, the original first.
- The loop names each cell after its number, `n1` to `n100`, and writes the number into its
  label.

Every cell is now an ordinary group. Click one: its name is in the element tree, and the console
knows it from now on:

```python
n37.label.markup      # '37'
n37.box.fill = "gold" # recolor one cell
```

Undo the gold before going on: Ctrl+Z.

## A title, by hand

Add the title the way you prefer. With the text tool, click above the grid and type; or in the
console:

```fairyflow hl_lines="9"
box = Rect(w=76, h=76, fill="#e6e3f3", corner_radius=12, name="box")
label = Text("1", size=32, name="label")
label.center = box.ref.center
cells = grid(Group(box, label), cols=20, rows=5, gap=12, at=(86, 400))
for n, cell in enumerate(cells, start=1):
    cell.name = f"n{n}"
    cell.label.markup = str(n)

title = Text("Sieve of Eratosthenes", size=72, weight="bold", x=86, y=230, name="title")
```

Then nudge things on the canvas until they sit well: drag the title, or drag a rectangle around the
whole grid and move it. Nothing reruns, so nothing undoes your adjustments.

**Next:** [crossing out](2-sieve.md).
