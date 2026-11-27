---
icon: lucide/folder-git-2
---

# Project files and git

A project is a flat folder:

```text
my_talk/
├── project.toml     # scene order, resolution, defaults, font paths, editors
├── prologue.py      # optional console helpers
├── assets/          # images, including new drawings
├── .history/        # console history, per scene
└── scenes/
    ├── intro.json
    └── results.json
```

## project.toml

The manifest is small and partly hand-edited, so it is TOML. The editor rewrites it carefully and
keeps your comments and ordering.

```toml
schema_version = 8
resolution = [1920, 1080]
scenes = ["intro", "results"]   # the order of the talk

[defaults]
background = "#14151fff"
fill = "#968ae0ff"
stroke = "#ffffffff"            # optional; used when an outline width is set
stroke_width = 0
dash = [8, 4]                   # optional: dashes of new outlines and lines
line_cap = "round"              # optional: "flat" (default), "round" or "square"
corner_radius = 0

[defaults.text]                 # copied into each new text; every key is optional
font = "DejaVu Sans"            # default "sans-serif"
size = 48
weight = 400                    # 1 to 1000, or "normal" / "bold"
italic = false
color = "#ffffffff"

[defaults.code]                 # the same keys, plus the highlighting theme
font = "DejaVu Sans Mono"       # default "monospace"
size = 32
theme = "base16-ocean.dark"

[defaults.fonts]
paths = ["../fonts"]            # relative to the project, or absolute

[editors]
svg = "inkscape"                # opens .svg images from "Open in"
```

`dash` and `line_cap` under `[defaults]` give every new shape outline, line and arrow its
[dashes and line ends](shapes.md#dashes-and-line-ends), from the tools and the console alike, and so
does a stroke added to an element that had none. What the console call says wins (`dash=[]` for
solid). Changing the defaults later leaves existing elements as they are. A negative length or an
unknown line end is an error that names the setting.

Every `[defaults]` entry except `background`, `fill`, `stroke_width` and `corner_radius` is
optional. The gear button in the top bar, or `project.edit()` in the console, opens
`project.toml` in the editor itself. Save with Ctrl+S: the change applies at once and undoes in one
step. Settings that are not valid are not saved; the error shows its line. If the file changed on
disk since you opened it, the editor asks before overwriting it. A `toml` entry under `[editors]` is
no longer used; image editors under `[editors]` still are. Editing the file elsewhere works too (see
[Changes on disk](#changes-on-disk)).

From the console, `project.background = "white"` changes the default background, and
`scene.background = "green"` gives one scene its own; set it to `None` to use the project's again.
A scene's own background is stored in its scene file.

## Creating a project

`ff2 open` on a folder without a project asks before creating one, and asks for a theme:

- **dark** (the default): a dark background with white text;
- **light**: a white background with black shapes, outlines and text, and code highlighting meant
  for a light background.

Without a terminal, pass `--yes` to create the project without asking. `--theme dark` or
`--theme light` picks the theme without asking.

A new `project.toml` ends with every option as a comment, with a line or two on what it does, so
uncomment what you need. The editor keeps these comments when it rewrites the file. Existing
projects do not get them. A setting the editor does not know, such as a misspelled key, is reported
in Problems, and the rest of the file still applies.

## Scene files

Scene files are written by the editor and are not meant to be edited by hand; the element tree is
the human view. They are still friendly to version control:

- one JSON file per scene, named after the scene;
- stable key and element order, so saving an unchanged scene changes nothing;
- whole milliseconds for times and rounded coordinates, so there is no float noise in diffs;
- a schema version, so older projects open in newer versions.

An outline is stored with its color and width, and, only when they are not the usual ones, its
dashes and line ends:

```json
"stroke": { "color": "#222222ff", "width": 2, "dash": [12, 6], "dash_offset": 3, "line_cap": "round" }
```

## Changes on disk

When a scene file or `project.toml` changes on disk while the editor is open (a `git checkout`, a
pull, a hand edit), the editor loads it as a change you can undo. Image files reload too, but are
never part of undo.

`[defaults.text]` and `[defaults.code]` are used only when an element is created: changing them
never restyles existing slides. A value that cannot be used is reported, and only that key falls
back to its built-in value.

## Colors

A talk usually has a small palette. Name its colors once under `[colors]` and use the names
anywhere a color is accepted: fills, outlines, text and code colors, backgrounds, keyframes and
`<text color='…'>` spans.

```toml
[colors]
accent = "orange"       # brand
muted = "#a8a4c8"
```

```python
r = Rect(fill="accent")
t = Text("A <text color='muted'>quiet</text> word")
t.color = "accent"
```

Every color field in the Properties panel has a menu of these colors, in the order of the file.

- An element keeps the name, so changing the value in `project.toml` recolors everything that
  uses it. Undo puts the old value back.
- Removing a color that is still used turns each use into its last value, and a message says how
  many there were. Undo brings the name back.
- A name uses lowercase letters, digits, `_` and `-`. It cannot be a standard color name such as
  `red`, and its value must be a real color, not another name. If a value you type is not a
  color, the name keeps its previous value and the problem is reported.
- `[defaults]`, `[defaults.text]` and `[defaults.code]` may name a project color too. A new
  element then keeps the name.

## Fonts

All font settings live under `[defaults.fonts]`:

```toml
[defaults.fonts]
paths = ["../fonts"]            # folders to load fonts from, besides the system's
monospace = "JetBrains Mono"    # what the generic family "monospace" means
sans-serif = "Inter"
```

- `paths` are relative to the project or absolute, so fonts do not have to be copied into every
  project.
- The other keys map a generic family to a font: `serif`, `sans-serif`, `monospace`, `cursive`,
  `fantasy`, `system-ui`, `ui-serif`, `ui-sans-serif`, `ui-monospace`, `ui-rounded`, `emoji`,
  `math` or `fangsong`. Without an alias, the system decides, so a project can look different on
  another machine.
- New text gets the font `sans-serif` and new code `monospace` unless `[defaults.text]` or
  `[defaults.code]` say otherwise, so these two aliases decide what new elements look like.
- An alias to a font that is not found is reported, and the system's choice is used.
- With `FF2_SYSTEM_FONTS=0` the editor uses only the project's fonts, which is how the
  documentation's pictures look the same on any machine.

## What to commit

Commit `project.toml`, `scenes/`, `assets/` and `prologue.py`. Whether to commit `.history/` is up to
you: it is convenient across machines, and nothing ever runs from it.

!!! todo "Export"
    Packaging a talk into a single file, with every asset and font embedded, comes with
    [Export](export.md).
