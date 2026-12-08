---
icon: lucide/type
---

# Text and markup

**Reference:** [`Text()`](../reference/constructors.md#fairyflow.Text)

A text element is written as markup: plain words, `<text>` spans that style a part of the text,
and tags that mark parts you want to point at. The look of the whole text is set on the element:

```fairyflow
Text("Plain and <text color='#d99a06' size='72' weight='bold'>styled</text> words", x=160, y=200)
Text("Big, <text italic='true'>italic</text> and <text font='DejaVu Sans Mono'>mono</text>", size=64, x=160, y=400)
```

## The whole text

`font`, `size`, `weight`, `italic` and `color` style the whole text. Give them to `Text()`, or set
them on the element later; the Properties panel shows and edits them too:

```fairyflow
t = Text("Hello <text color='#d99a06'>world</text>", size=96, color="#2b7fd4", x=160, y=300)
t.font = "DejaVu Sans Mono"
t.weight = 700        # or "bold"; 400 is "normal"
t.italic = True
```

Each of the five comes from the text's [style](styles.md), the built-in `text` style unless you
name another with `style=`, until you set it on the element. Changing the style restyles every
text that does not set that property itself. `t.inherit("size")` takes it from the style again;
`None` is refused.

Prefer these to a span around the whole text: a span always wins over the element's own values,
so changing the size in the panel or in a style would then seem to do nothing.

## Spans

`<text>` styles a part of the text, with any of:

| Attribute | Example |
|---|---|
| `color` | `color='red'`, `color='#77739a'`, or a [color constant](project-files.md#constants) such as `color='accent'` |
| `size` | `size='60'` (slide pixels) |
| `font` | `font='DejaVu Sans Mono'` |
| `weight` | `weight='bold'` |
| `italic` | `italic='true'` |

Spans nest, and inner spans override outer ones. Unset values come from the element itself.
Values may be in `'single'` or `"double"` quotes, as long as the ends match.

Spans are on for text. `text.rich = False` (the **markup** switch in the Text tab) shows the words
exactly as written, `<text …>` included, while `«name:…»` tags still work.

## Line breaks

Lines break only where you put a newline. There is no automatic wrapping.

```fairyflow
Text("""First line
Second line
Third, a little longer line""", size=56, x=160, y=240)
```

## Tags

`«name:…»` marks a part of the text as a tag. The tag does not show, but its box can be pointed
at, placed against and highlighted:

```fairyflow
quote = Text("Simple is better than «key:complex».", size=64, x=160, y=300)
note = Text("↑ this word", size=40, color="#d99a06")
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

!!! console

    Set `markup`:

    ```python
    title.markup = "<text size='96'>A better title</text>"
    ```

!!! editor

    Select a text and click its markup in the Properties panel's Text tab, or double-click the
    text on the canvas. The canvas updates as you type, and Ctrl+T or Alt+T wraps the selected
    words in a tag.

For formulas, use a math element instead: see [Math](math.md).
