---
icon: lucide/code
---

# Code slides

**Reference:** [`Code()`](../reference/constructors.md#fairyflow.Code)

Code slides are one of the main reasons FairyFlow exists: highlighted code, with parts you can point at,
annotate and reveal.

```fairyflow
Code("""fn main() {
    let names = vec!["Ada", "Grace"];
    for name in &names {
        println!("Hello, {name}!");
    }
}""", language="rust", x=160, y=200, size=60)
```

`language` picks the highlighting, such as `python`, `rust` or `javascript`, or `text` for none.
Like text, code has `font`, `size`, `weight`, `italic` and `color`, plus `theme`. Each comes from
the code's [style](styles.md), the built-in `code` style unless you name another, until you set it
on the element. Highlighting colors win over `color`, which colors code without highlighting
(`language="text"`); without a color in any style, such code takes the theme's text color. The theme's own bold and italic apply on top of
`weight` and `italic`.

## Tags in code

In code, tags have a meaning: `«name:…»` marks a part, and `<` and `>` are written as they
are, so generics and HTML need no escaping. By default that is all (see
[Styling parts of code](#styling-parts-of-code) for the one other thing).

```fairyflow
code = Code("""fn first<T: Clone>(items: &[T]) -> T {
    items[0].«clone:clone»()
}""", language="rust", x=160, y=300, size=60)
note = Text("a copy, not a borrow", size=40, color="#d99a06")
note.top = code.ref.tag("clone").bottom + 24
```

## Styling parts of code

Set `rich = True` and `<text …>…</text>` spans work in code as they do in
[text](text.md#spans): `color`, `font`, `size`, `weight` and `italic`, nested if you like. A span
replaces the highlighting field by field, so a span that only sets `weight` keeps the theme's
color, and one that sets `weight='300'` or `italic='false'` takes away what the theme made bold
or italic.

```fairyflow
code = Code("""fn <text weight="800" color="#e03e3e">main</text>() {
    let v: Vec<u8> = vec![];
}""", language="rust", x=160, y=300, size=60)
code.rich = True
```

Only `<text` means anything. `Vec<u8>`, `a < b` and `<div>` stay as they are. To write the span
syntax itself, put a backslash before it: `\<text` and `\</text>` are the characters. A span that
is never closed, or a `</text>` with nothing to close, is an error, and turning `rich` on over
source with one is refused. In the panel, **markup** in the Text tab switches this on and off.

## Lines

Lines are addressable without tags, numbered from 1:

```fairyflow
code = Code("""total = 0
for x in range(10):
    total += x
print(total)""", language="python", x=160, y=300, size=64)
line = code.lines(2, 3)
mark = Rect(w=line.w + 40, h=line.h + 16, fill="#56b6c233")
mark.center = code.ref.lines(2, 3).center
```

`code.line(n)` is one line and `code.lines(first, last)` a range. Both are *parts* with a box and
anchors, like tags.

## Revealing step by step

Combine parts with cues and lifetimes (see [Animation](animation.md)) to walk through code:

```fairyflow show="cues"
code = Code("""def area(w, h):
    «ret:return» w * h""", language="python", x=160, y=300, size=64)
cue()
note = Text("← the result", size=40, color="#d99a06")
note.left = code.ref.tag("ret").right + 260
note.born = 2
```

## Zooming to a line

Put the code in a group with a fixed size, and `zoom_to()` brings a line or a tag up close (see
[Zoom](zoom.md)):

```fairyflow animate
code = Code("""total = 0
for x in range(10):
    total += x
print(total)""", language="python", x=40, y=40, size=48)
view = Group(code, w=1200, h=500)
view.place(360, 290)
cue()
view.zoom_to(code.line(3), at=0.2)
```

!!! todo "Highlight properties"
    Dimming and emphasizing lines and tokens as keyframable properties are planned. Scrolling
    through long code is out of scope.

!!! todo "Tag syntax"
    The `«name:…»` tag syntax shared by text and code is not final.
