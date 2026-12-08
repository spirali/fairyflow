---
icon: lucide/sparkles
---

# About FairyFlow

<p align="center">
  <img src="assets/logo.png" alt="FairyFlow logo" width="380"/>
</p>

**FairyFlow 2** is an interactive + programmable tool for slides. 
Image an Inkspace-like tool with:

* first class slide support 
* (almost) every property can be dynamically evualuted expression
* First class support for custom made Python components in scenes
* Everything what can be done GUI can be done in Python console

```fairyflow-shot typed="scene.find(lambda e: e.y > 500)" show_code="false"
title = Text("Animated slides", size=96, weight="bold", x=160, y=120, name="title")
row = [Rect(x=160 + i * 330, y=560, w=280, h=280, corner_radius=24) for i in range(5)]
Code("for box in scene.find(lambda e: e.y > 500):\n    box.fill = 'gold'", language="python", x=160, y=330, size=40)
```

*The editor: scenes and elements on the left, the slide in the middle, the console and timeline
below. While you type, the elements a command would affect glow on the canvas.*

## Additional key features

- **Present and export:** present with a twin view, export to a single-file package for the
  standalone player, or to PDF.
- **Mathematics** [Typst](https://typst.app/) render integrated to get top class math rendering.
- **Code** Code highgliting.
- **Krita for drawing:** new drawings open in Krita, and the slide updates every time you save.

## Where to go next

- [Philosophy](philosophy.md): why the document, not a script, is the source of truth.
- [Get started](getstarted.md): install FairyFlow and make a first slide.
- [Concepts](concepts.md): scenes, elements, cues, expressions and components in a few minutes.
- [Tutorial](tutorial/index.md): build a small talk step by step.
