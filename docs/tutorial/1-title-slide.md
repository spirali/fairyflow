---
icon: lucide/type
---

# 1. A title slide

A new project has one empty scene. Make it the title slide by giving it a name:

```python
scene.name = "title"
```

## The title

`size` and `weight` set the look of the whole text. Its words can also hold `<text>` spans that
style a part of it; see [Text and markup](../guides/text.md).

```fairyflow
title = Text("Animated slides", size=110, weight="bold", name="title")
title.center_on_slide(keep=True)
```

`name="title"` gives the element a name, so the console knows it as `title` from now on, not just
by its automatic ID `text1`. `center_on_slide(keep=True)` binds it to the middle
of the slide, so it stays centered if you later change the words.

## A subtitle that follows the title

Place the subtitle relative to the title instead of at fixed coordinates:

```fairyflow hl_lines="4 5"
title = Text("Animated slides", size=110, weight="bold", name="title")
title.center_on_slide(keep=True)

subtitle = Text("without writing a script", size=48, color="#77739a", name="subtitle")
subtitle.top = title.ref.bottom + 30
```

`title.bottom` is an *anchor*, the middle of the title's bottom edge. Assigning it to
`subtitle.top` puts the middle of the subtitle's top edge there, 30 pixels lower. Drag the title
on the canvas and the subtitle comes along.

## A finishing touch

A thin line under the subtitle, placed the same way:

```fairyflow hl_lines="7 8"
title = Text("Animated slides", size=110, weight="bold", name="title")
title.center_on_slide(keep=True)

subtitle = Text("without writing a script", size=48, color="#77739a", name="subtitle")
subtitle.top = title.ref.bottom + 30

rule = Rect(w=240, h=6, fill="#d99a06", corner_radius=3, name="rule")
rule.top = subtitle.ref.bottom + 40
```

That is the whole title slide. Every command so far is also one undo step, so Ctrl+Z steps back
through them.

**Next:** [a list revealed point by point](2-reveal-list.md).
