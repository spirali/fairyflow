---
icon: lucide/type
---

# Text and markup

A text element is written as markup: plain words, `<text>` spans for style, and tags that mark
parts you want to point at.

```fairyflow
Text("Plain and <text color='#f5c542' size='72' weight='bold'>styled</text> words", x=160, y=200)
Text("<text size='64'>Big, <text italic='true'>italic</text> and <text font='DejaVu Sans Mono'>mono</text></text>", x=160, y=400)
```

## Styles

`<text>` sets any of:

| Attribute | Example |
|---|---|
| `color` | `color='red'`, `color='#a8a4c8'`, or a [color constant](project-files.md#constants) such as `color='accent'` |
| `size` | `size='60'` (slide pixels) |
| `font` | `font='DejaVu Sans Mono'` |
| `weight` | `weight='bold'` |
| `italic` | `italic='true'` |

Spans nest, and inner spans override outer ones. Unset values come from the element's base style.
Values may be in `'single'` or `"double"` quotes, as long as the ends match.

Spans are on for text. `text.rich = False` (the **markup** switch in the Text tab) shows the words
exactly as written, `<text …>` included, while `«name:…»` tags still work.

## Base style

`font`, `size`, `weight`, `italic` and `color` on the element itself style the whole text, beneath
any spans. They are handy for restyling an existing text without touching its markup, and the
Properties panel shows and edits them too:

```fairyflow
t = Text("Hello <text color='#f5c542'>world</text>", x=160, y=300)
t.color = "#88ccff"
t.size = 96
t.font = "DejaVu Sans Mono"
t.weight = 700        # or "bold"; 400 is "normal"
t.italic = True
```

Each of the five comes from the text's [style](styles.md), the built-in `text` style unless you
name another with `style=`, until you set it on the element. Changing the style restyles every
text that does not set that property itself. `t.inherit("size")` takes it from the style again;
`None` is refused.

## Line breaks

Lines break only where you put a newline. There is no automatic wrapping.

```fairyflow
Text("""<text size='56'>First line
Second line
Third, a little longer line</text>""", x=160, y=240)
```

## Tags

`«name:…»` marks a part of the text as a tag. The tag does not show, but its box can be pointed
at, placed against and highlighted:

```fairyflow
quote = Text("<text size='64'>Simple is better than «key:complex».</text>", x=160, y=300)
note = Text("<text size='40' color='#f5c542'>↑ this word</text>")
note.top = quote.ref.tag("key").bottom + 20
```

A tag also has a `baseline` anchor, for lining things up with the letters.

## Formulas

Math is an element of its own, written in Typst's syntax: see [Math](math.md). To set a formula
within a sentence, place it on the baseline of a tag, as shown
[there](math.md#placing-on-a-baseline).

## Special characters

Write `\<`, `\«` and `\»` for the characters themselves. In Python strings, that means `"\\<"`
or a raw string `r"\<"`.

## Editing

Select a text and click its markup in the Properties panel's Text tab (or double-click the text on
the canvas) to edit it. The canvas updates as
you type, and Ctrl+T or Alt+T wraps the selected words in a tag. From the console, set `markup`:

```python
title.markup = "<text size='96'>A better title</text>"
```

!!! todo "Math"
    Formulas typeset with Typst are planned after the MVP.
