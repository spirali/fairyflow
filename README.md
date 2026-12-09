<p align="center">
  <img src="docs/assets/logo.png" alt="FairyFlow logo" width="380"/>
</p>

# FairyFlow

**FairyFlow 2** is an *interactive* and *programmable* tool for creating animated slides.

* First-class support for slides and animations
* First-class support for your own Python components in scenes
* Everything you can do in the GUI, you can also do in the Python console

<p align="center">
  <img src="docs/assets/editor-screenshot.png" alt="The FairyFlow editor"/>
</p>

Use the mouse for simple things and Python for hard things, on the same slides. To put a text on a
slide, type it and drag it to its place. To work with many elements, or to change them by a rule,
use the console:

```python
title = Text("Animated slides", size=96, weight="bold", x=160, y=120)
row = [Rect(x=160 + i * 330, y=560, w=280, h=280, corner_radius=24) for i in range(5)]
for box in scene.find(lambda e: e.y > 500):
    box.fill = "gold"
```

The console also shows each GUI action as the command it stands for: drag a box and you see
something like `rect1.move(42, -10)`.

## More features

- **Export:** to a single-file package for the standalone player, or to PDF.
- **Math:** high-quality math rendering by [Typst](https://typst.app/).
- **Code:** syntax highlighting; pointing into the slides.
- **Drawing:** new drawings open in [Krita](https://krita.org), and the slide updates every time
  you save.
- **Expressions:** most properties can be expressions, so an element can depend on other
  elements, e.g. `label.top = photo.ref.bottom + 20`.

## Install

FairyFlow runs on Linux, macOS and Windows. It needs Python 3.12 or newer and a web browser.

```bash
pip install fairyflow
```

To draw slides by hand, also install [Krita](https://krita.org).

## Open a project

```bash
fairyflow open my_talk
```

This opens the project in a browser window. If the folder has no project yet, it first asks
whether to create one. Edits are saved automatically.

## Documentation

- [Philosophy](docs/philosophy.md)
- [Get started](docs/getstarted.md): install FairyFlow and make a first slide.
- [Tutorial](docs/tutorial/index.md): build a small talk step by step.
- [Tutorial: the sieve](docs/tutorial-sieve/index.md): an animation with a hundred elements, made
  with Python and the editor together.
- [Concepts](docs/concepts.md): scenes, elements, cues, expressions and components in a few
  minutes.
- [API reference](docs/reference/index.md)

To build the documentation site locally, run `uv run fairyflow-docs build`, or
`uv run fairyflow-docs serve` to preview it.

## License

FairyFlow is dual-licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your
option. Licenses of bundled third-party code are listed in
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
