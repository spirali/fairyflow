---
icon: lucide/package
---

# Export and play

An exported talk plays on any computer, without the project and without Python. There are two
outputs: a **package** that the FairyFlow player plays, and a **PDF** for handouts and organizers.
Exporting changes nothing in the project and is not an undo step.

## Export a package

In the console, or from the commands (Ctrl+K, **Export package**):

```python
export_package()                          # export/<project-folder>.ffpkg
export_package("handout/talk.ffpkg")      # a path relative to the project folder
```

The console reports what it wrote:

```text
exported 12 scenes, 41 stops to /home/you/talks/my_talk/export/my_talk.ffpkg (8.3 MB)
```

Without a path the package goes to the project's `export/` folder, which is created when missing.
If your project is under version control, add `export/` to its `.gitignore`. The function returns
the path it wrote, and adds `.ffpkg` to a path without it.

### What a package holds

Everything the talk needs to look the same elsewhere:

- every scene, with the slide size, the background and the constants. Every element is stored with
  the appearance its [style](styles.md) gives it, so the player needs no styles;
- every image, including the files an SVG image links to. A Krita drawing is stored as its merged
  image, and an SVG is stored unchanged, so it stays sharp at any size;
- every font face the talk uses, including the faces that fill in characters the chosen font
  lacks. The player never uses the computer's own fonts;
- a finished drawing of every [formula](math.md). The player only draws it, so a talk looks the
  same in a later player and needs no typesetter. A formula that does not typeset stops the
  export, naming its scene and element, as does one that takes too long (try exporting again);
- the results of the [Python functions](expressions.md#python-functions) that expressions call;
- [components](components.md) as they are stored in the scene.

Exporting the same talk twice gives the same file, byte for byte.

### Stops

A **stop** is where playback waits for you: a scene's start, and the end of each of its segments.
A scene with two cues has three segments and four stops.

### Missing images and fonts

If the talk uses an image or a font that is not there, nothing is written, an earlier export stays
as it was, and the error lists every missing item with the scenes that use it:

```text
ExportError: export_package: 2 missing items, nothing was written:
  image "assets/logo.svg": not found (scenes: intro, outro)
  font "Fira Sans": font not found (scenes: results)
```

Other problems that the editor shows, such as bindings that depend on each other in a loaded file,
do not stop the export. They are printed as warnings.

### Python functions

Export runs each [registered function](expressions.md#python-functions) your expressions call over
the whole of every scene that uses it (it **bakes** them), as Play and Present do, and puts the
results in the package. The player plays from those results and never runs Python.

If a function raises, returns the wrong kind of value, or is not registered, which includes a
project you have not trusted, nothing is written. The error names the scene, the time, the
element and property, together with any missing files:

```text
ExportError: export_package: 2 problems, nothing was written:
  scene "waves" at 1.233 s: dot.y: wave() raised ValueError: phase out of range
  scene "grid": cell() is not registered (used by box.x, label.x)
```

### Components

A component's children are stored in the scene, so the package carries them like any other
element. Export never runs a [generator](components.md). A component the editor marks as out of
date (stale) is exported as stored, with a warning such as `component chart is stale (…)`.
Run **Update stale components** in the command palette, or `ff.update_stale()`, before exporting to
bring them up to date.

## Play a package

```bash
fairyflow play export/my_talk.ffpkg               # one window
fairyflow play export/my_talk.ffpkg --twin        # a projector window and a presenter window
fairyflow play export/my_talk.ffpkg --scene 3     # start at the third scene
fairyflow play export/my_talk.ffpkg --scene 3 --segment 2   # at its second segment
```

`fairyflow play` comes with the editor. For a computer without Python, build the player on its own with
`cargo build -p fairyflow-player --release` and run `fairyflow-player` with the same arguments.

The player opens in a window: move it to the screen you want and press F5 for full screen. It
shows the slide fitted on black, drawn sharp at the screen's own resolution, and plays it as the
editor does.

| Key | Action |
|---|---|
| Right, Page Down, Space, Enter | Next: play to the next stop, on into the next scene |
| Left, Page Up | Back: play the last segment in reverse; again within a second, jump to its start |
| Home, End | The talk's first and last stop |
| Ctrl+Home, Ctrl+End | The current scene's start and end |
| Shift+Page Down, Shift+Page Up | The next or previous scene's start |
| F5, F11 | Full screen on and off, for the window you are in |
| Esc | Leave full screen. It never quits |
| Q or Ctrl+Q, twice within two seconds | Quit |

A presentation clicker sends Page Down and Page Up, so it works as it is. Closing a window from its
title bar quits at once.

### Twin view

With `--twin` there are two windows that always show the same moment, and the keys work in either.

- The **projector** window shows only the slide. Drag it to the projector's screen and press F5.
- The **presenter** window shows the current slide, a preview of the next stop, the scene
  ("Scene 3 of 12 · results") and the position within it ("stop 2 of 5"). The "Press Q again to
  quit" hint appears only here.

Until the first release, a package plays only in a player of the same version. Export it again
after updating FairyFlow.

## Export a PDF

In the console, or from the commands (Ctrl+K, **Export PDF**):

```python
export_pdf()                     # export/<project-folder>.pdf
export_pdf("handout/talk.pdf")
```

The PDF has **one page for each stop**, in the talk's order, at the slide's proportions. Each page
shows the slide as it is when playback waits there, including the values Python functions give.
Text can be selected and searched, and shapes, text, formulas and SVG images stay sharp at any
zoom. Formulas are drawn as shapes, so their text cannot be selected. Missing files and failing
functions stop it in the same way as a package. A formula that does not typeset, which only a
hand-edited file can hold, shows its placeholder and is reported as a warning; one that takes too
long stops the export.

!!! todo "Font subsetting in packages"
    A package embeds whole font files. Embedding only the characters a talk uses may come later.

## Later

| Format | Purpose |
|---|---|
| MP4 video | Recordings |
| Self-contained HTML (a web player) | Playing on any computer without installing anything |
