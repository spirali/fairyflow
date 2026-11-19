---
icon: lucide/code
---

# Code slides

Code slides are one of the main reasons ff2 exists: highlighted code, with parts you can point at,
annotate and reveal.

```ff2
Code("""fn main() {
    let names = vec!["Ada", "Grace"];
    for name in &names {
        println!("Hello, {name}!");
    }
}""", language="rust", x=160, y=200, size=60)
```

`language` picks the highlighting, such as `python`, `rust` or `javascript`, or `text` for none.
Like text, code has `font`, `size`, `weight`, `italic` and `color`, plus `theme`, all copied from
`[defaults.code]` when it is created. Highlighting colors win over `color`, which colors code
without highlighting (`language="text"`). The theme's own bold and italic apply on top of
`weight` and `italic`.

## Tags in code

In code, only tags have a meaning: `«name:…»` marks a part, and `<` and `>` are written as they
are, so generics and HTML need no escaping.

```ff2
code = Code("""fn first<T: Clone>(items: &[T]) -> T {
    items[0].«clone:clone»()
}""", language="rust", x=160, y=300, size=60)
note = Text("<text size='40' color='#f5c542'>a copy, not a borrow</text>")
note.top = code.ref.tag("clone").bottom + 24
```

## Lines

Lines are addressable without tags, numbered from 1:

```ff2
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

```ff2 show="cues"
code = Code("""def area(w, h):
    «ret:return» w * h""", language="python", x=160, y=300, size=64)
cue()
note = Text("<text size='40' color='#f5c542'>← the result</text>")
note.left = code.ref.tag("ret").right + 260
note.born = 2
```

!!! todo "Highlight properties and zoom"
    Dimming and emphasizing lines and tokens as keyframable properties, and `zoom_to()` a line or
    token, are planned. Scrolling through long code is out of scope.

!!! todo "Tag syntax"
    The `«name:…»` tag syntax shared by text and code is not final.
