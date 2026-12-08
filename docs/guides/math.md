---
icon: lucide/sigma
---

# Math

**Reference:** [`Math()`](../reference/constructors.md#fairyflow.Math)

A math element is one formula, written in [Typst's math syntax](https://typst.app/docs/reference/math/):
what you would put between `$…$` in a Typst document. LaTeX syntax is not read.

```fairyflow
Math("x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)", x=360, y=380, name="quad")
quad.size = 96
```

It is drawn as vector shapes everywhere: on the canvas, in the thumbnails, when presenting, in the
player and in PDF export, where it stays sharp at any zoom. It moves, scales, fades, is animated
and takes part in groups, rows and columns as a text element does. Its width and height come from
the formula.

## Creating

!!! console

    `Math(source, x=None, y=None, name=None, style=None)` creates one. Without a position its
    parent places it: centered on the slide, or in the run of a row or column.

!!! editor

    Choose the **Math** tool (key M), click on the canvas and type. The formula appears as you
    type and is kept when you leave the editor; leaving with nothing typed leaves nothing. The
    console shows the command that makes the same element.

## Editing

!!! console

    Set `source`:

    ```fairyflow
    formula = Math("e^(i pi) + 1 = 0", x=560, y=420)
    formula.size = 96
    formula.source = "e^(i pi) = -1"
    ```

!!! editor

    Select a formula and type in its **Text** tab, or double-click it (or press Enter) to put the
    cursor there. Leaving the editor makes one undo step.

The source is used as written: the `{name}` substitutions of text do not apply, because braces are
part of Typst math. In a Python string, write Typst's line break `\` as `\\`, or use a raw string
such as `r"a \ b"`.

## Style, color and size

A formula takes its **color** and **size** from its [style](styles.md): the built-in `text` style
unless you name another. So it matches the text beside it, and follows when the style changes.
`font`, `weight` and `italic` do not apply to math.

```fairyflow
project.styles.new("body", base="text", color="#2b6fd4", size=64)
Text("Solve:", x=260, y=300, style="body")
Math("a x^2 + b x + c = 0", x=560, y=300, style="body")
Math("text(fill: #red, a) + b", x=560, y=500, style="body")
```

`size` is the font size in slide pixels. Setting `color` or `size` on one element changes only
that element, and `formula.inherit("color")` takes the style's again. A color set inside the
source, as with `text(fill: #red, a)`, wins for the part it covers.

## Errors

Source that does not typeset is refused, and nothing changes. The console says where the problem
is:

```python
Math("x + foo(3)")
# ValueError: Math(): line 1, column 5: unknown variable: foo
```

While you type in the editor, the problem is underlined, the message appears under the source and
the canvas keeps the last formula that typeset. Leaving the editor then keeps that one.

A scene file edited by hand, or merged, may hold a formula that does not typeset. The scene still
opens: the formula is drawn as a hatched placeholder, and **Problems** names it with the line and
column. A package export refuses such a formula and names its scene and element; a PDF export
shows the placeholder and warns.

## What a formula cannot do

- Read files or load packages: `#read`, `#image`, `#import` and `#include` are refused.
- Change the page or the document, or ask for today's date.
- Use other fonts. Every formula is set in New Computer Modern Math, which comes with FairyFlow.
  A character the font does not have shows as a placeholder.
- Take more than 2 seconds. A formula that does is refused; FairyFlow finishes typesetting it in
  the background, so on a slow or busy computer the same edit may work a moment later.
- Use the color `#010203` for a part of its own: that exact color stands for the element's color.

## Placing on a baseline

A formula has a `baseline`, that of its first line, and an `ascent`: the distance from its top
down to the baseline. To set a formula on the baseline of the words beside it, put a
[tag](text.md#tags) in the text and bind the formula's `y`:

```fairyflow
words = Text("so «x:the root» is", size=64, x=480, y=420)
root = Math("x_1", style="text")
root.size = 64
root.x = words.ref.tag("x").right + 160
root.y = words.ref.tag("x").baseline - root.ref.ascent
```

Arrows and expressions use a formula's box as they do any element's:

```fairyflow
quad = Math("x^2 + y^2 = r^2", x=800, y=420)
quad.size = 80
pointer = Arrow((320, 800), (480, 800))
pointer.end = quad.ref.left_center
```

## Cheat sheet

| For | Write |
|---|---|
| Fraction | `(a + b) / c`, `frac(a, b)` |
| Subscript, superscript | `x_1`, `x^2`, `sum_(k=1)^n k` |
| Roots | `sqrt(x)`, `root(3, x)` |
| Matrix, vector | `mat(a, b; c, d)`, `vec(x, y)` |
| Cases | `cases(1 &"if" x > 0, 0 &"otherwise")` |
| Aligned lines | `a &= b + c \ &= d` |
| Greek letters | `alpha beta gamma`, `Gamma Omega`, `pi` |
| Words | `"if"`, `"area"` |
| Operators | `integral_0^1 x dif x`, `lim_(x -> 0)`, `<=`, `!=`, `approx`, `times`, `dot` |
| Color | `text(fill: #red, a)`, `text(fill: #rgb("#d99a06"), b)` |

```fairyflow
formulas = [
    "mat(a, b; c, d) vec(x, y) = vec(e, f)",
    "f(x) = cases(1 &\"if\" x > 0, 0 &\"otherwise\")",
    r"(a + b)^2 &= (a + b)(a + b) \ &= a^2 + 2 a b + b^2",
    "integral_0^1 x^2 dif x = text(fill: #rgb(\"#d99a06\"), 1/3)",
]
for i, source in enumerate(formulas):
    Math(source, x=480, y=100 + i * 240)
```

Typst's [math reference](https://typst.app/docs/reference/math/) lists every function and symbol.
Formulas inside a line of text, pointing at a part of a formula and animating one formula into
another are not there yet; split a formula into several elements for now.
