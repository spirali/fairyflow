---
icon: lucide/code
---

# 3. A code slide

```python
project.add_scene("code").open()
```

## Highlighted code with a tag

`Code` highlights source code. A *tag*, written `«name:…»`, marks a part you want to point at
later. It does not show on the slide, and `<` and `>` in the code mean nothing special.

```fairyflow
code = Code("""def area(w, h):
    «ret:return» w * h

print(area(3, 4))""", language="python", x=200, y=260, size=64, name="code")
```

## A highlight that appears on a click

A translucent rectangle placed on line 2 by an expression, born in the second segment:

```fairyflow show="cues" hl_lines="6 7 8 9 10"
code = Code("""def area(w, h):
    «ret:return» w * h

print(area(3, 4))""", language="python", x=200, y=260, size=64, name="code")

line = code.line(2)
mark = Rect(w=line.w + 40, h=line.h + 12, fill="#f5c54233", name="mark")
mark.center = code.ref.lines(2, 2).center
cue()
mark.born = 2
```

`code.line(2)` is the second line as a *part*, with a box and anchors like an element. Because the
highlight is placed by an expression, it stays on the line if you move the code.

## A note attached to a token

```fairyflow show="cues" hl_lines="12 13 14 15 16"
code = Code("""def area(w, h):
    «ret:return» w * h

print(area(3, 4))""", language="python", x=200, y=260, size=64, name="code")

line = code.line(2)
mark = Rect(w=line.w + 40, h=line.h + 12, fill="#f5c54233", name="mark")
mark.center = code.ref.lines(2, 2).center
cue()
mark.born = 2

note = Text("the result", size=40, color="#d99a06", name="note")
note.left = code.ref.tag("ret").right + 440
note.born = 2
pointer = Arrow((0, 0), (10, 10), stroke="#d99a06", stroke_width=4, name="pointer")
pointer.start = note.ref.left_center + (-20, 0)
pointer.end = code.ref.lines(2, 2).right_center + (16, 0)
pointer.born = 2
```

`code.tag("ret")` is the tagged `return`, and the note follows it. Both ends of the arrow are
expressions too, one to the note and one to the end of the line, so editing the code moves the note
and the arrow with it. See
[Paths and arrows](../guides/paths-arrows.md).

!!! todo "Highlight properties"
    Dimming and emphasizing lines and tokens as keyframable properties of the code element is
    planned. Until then, a rectangle placed by an expression, as here, does the job.

**Next:** [a drawing](4-drawing.md).
