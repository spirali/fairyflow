---
icon: lucide/sparkles
---

# About FairyFlow

<p align="center">
  <img src="assets/logo.png" alt="FairyFlow logo" width="380"/>
</p>

**FairyFlow 2** is an *interactive* and *programmable* tool for creating animated slides.

* First-class support for slides and animations
* First-class support for your own Python components in scenes
* Everything you can do in the GUI, you can also do in the Python console

```fairyflow-shot typed="scene.find(lambda e: e.y > 500)" show_code="false"
title = Text("Animated slides", size=96, weight="bold", x=160, y=120, name="title")
row = [Rect(x=160 + i * 330, y=560, w=280, h=280, corner_radius=24) for i in range(5)]
Code("for box in scene.find(lambda e: e.y > 500):\n    box.fill = 'gold'", language="python", x=160, y=330, size=40)
```

*The editor. While you type a command, the elements it would change glow on the canvas.*

## More features

- **Export:** to a single-file package for the standalone player, or to PDF.
- **Math:** high-quality math rendering by [Typst](https://typst.app/).
- **Code:** syntax highlighting; pointing into the slides.
- **Drawing:** new drawings open in Krita, and the slide updates every time you save.

## Where to go next

- [Philosophy](philosophy.md)
- [Get started](getstarted.md): install FairyFlow and make a first slide.
- [Tutorial](tutorial/index.md): build a small talk step by step.
- [Tutorial: the sieve](tutorial-sieve/index.md): an animation with a hundred elements, made with
  Python and the editor together.
- [Concepts](concepts.md): scenes, elements, cues, expressions and components in a few minutes.
