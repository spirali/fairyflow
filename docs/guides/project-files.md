---
icon: lucide/folder-git-2
---

# Project files and git

A project is a flat folder:

```text
my_talk/
├── project.toml     # scene order, resolution, styles, constants, fonts, editors
├── prologue.py      # optional Python code: helpers, functions, generators
├── components/      # optional modules the prologue imports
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
schema_version = 9
resolution = [1920, 1080]
scenes = ["intro", "results"]       # the order of the talk
background = "#14151f"              # a color or a color constant's name
transition_ms = 500                 # recorded transitions between segments
transition_ease = "ease_in_out"     # linear, ease_in, ease_out, ease_in_out or step

[fonts]
paths = ["../fonts"]                # relative to the project, or absolute
monospace = "JetBrains Mono"

[constants]
accent = { color = "#f5a623" }
thick  = 6
dashed = { dash = [12, 6] }

[styles.shape]
fill = "#968ae0"
stroke_width = 0
corner_radius = 0

[styles.line]
stroke_color = "white"
stroke_width = 2

[styles.arrow]
stroke_color = "white"
stroke_width = 2
end_head = "triangle"

[styles.text]
font = "sans-serif"
size = 48
color = "white"

[styles.code]
font = "monospace"
size = 32
theme = "base16-ocean.dark"

[styles.connector]                  # a style of your own
stroke_color = "accent"
stroke_width = "thick"

[editors]
svg = "inkscape"                    # opens .svg images from "Open in"
py = "code -g {file}:{line}"        # opens the project's code
```

`resolution` and `scenes` are required; the rest is optional. The gear button in the top bar, or
`project.edit()` in the console, opens `project.toml` in the editor itself. Save with Ctrl+S: the
change applies at once and undoes in one step. A file that cannot be read is not saved; the error
shows its line. If the file changed on disk since you opened it, the editor asks before
overwriting it. A `toml` entry under `[editors]` is no longer used; image editors under
`[editors]` still are. Editing the file elsewhere works too (see
[Changes on disk](#changes-on-disk)).

From the console, `project.background = "white"` changes the default background, and
`scene.background = "green"` gives one scene its own; set it to `None` to use the project's again.
A scene's own background is stored in its scene file.

## Programs for files

`[editors]` names a program for each file extension: one text, or a list of the program and its
arguments. The file is added as the last argument. Images use Krita (`.kra`, `.png`) and Inkscape
(`.svg`) when nothing is set. The editor asks before it first starts a program a project names.

`py` is the program for the [project's code](prologue.md), used by **Edit code** and the links in
error messages. It has no default. In its arguments, `{file}` stands for the file and `{line}` for
the line; without `{file}`, the file is added at the end and the line is not passed. One text with
placeholders is split at its spaces; use a list if the program's path or an argument holds a space.

```toml
[editors]
py = "code -g {file}:{line}"                   # VS Code
# py = "subl {file}:{line}"                    # Sublime Text
# py = ["kitty", "nvim", "+{line}", "{file}"]  # Neovim in a terminal
```

## Styles

Each `[styles.<name>]` table is a [style](styles.md): a named set of appearance properties that
elements share. The five built-in styles `shape`, `line`, `arrow`, `text` and `code` give new
elements their look, and every element that does not set a property itself follows them.

| Property | How to write it |
|---|---|
| `fill`, `stroke_color`, `color` | `"#rrggbb"` or `"#rrggbbaa"`, a standard color name, or a color constant's name; `fill` also takes `"none"` and a gradient (below) |
| `stroke_width`, `dash_offset`, `corner_radius`, `start_head_size`, `end_head_size`, `size` | a number, or a number constant's name |
| `dash` | `[12, 6]` (`[]` is solid), or a dash constant's name |
| `line_cap` | `"flat"`, `"round"` or `"square"` |
| `start_head`, `end_head` | `"none"`, `"triangle"`, `"chevron"` or `"dot"` |
| `font`, `theme` | text, always taken as written |
| `weight` | 1 to 1000, `"normal"` or `"bold"` |
| `italic` | `true` or `false` |
| `base` | another style's name (not on a built-in style) |

A gradient fill is an inline table with its angle in degrees and its stops as `[position, color]`
pairs; a stop's color may be a color constant's name:

```toml
[styles.hero]
fill = { linear = { angle = 135, stops = [[0, "navy"], [1, "accent"]] } }
```

## Constants

Named values go in `[constants]`. How an entry is written decides its type; the editor never
guesses it from the text of a string.

```toml
[constants]
margin = 24                          # number
numbered = false                     # bool
title  = "#f5a623"                   # text, always
accent = { color = "#f5a623" }       # color
ink    = { color = "white" }         # color, by a standard name
spot   = { point = [100, 200] }      # point
dashed = { dash = [12, 6] }          # dash pattern
```

The TOML forms follow the console's own rule: a string is text, and a color is made explicitly
(`{ color = "…" }` in `project.toml`, `ff.color("…")` in the console).

A **color constant** is a project color. Use its name anywhere a color is accepted: fills,
outlines, text and code colors, backgrounds, keyframes, styles and `<text color='…'>` spans.

```python
r = Rect(fill="accent")
t = Text("A <text color='ink'>plain</text> word")
t.color = "accent"
project.constants.margin             # 24
```

Every color field in the Properties panel has a menu of the color constants, in the order of the
file. Styles may name number and dash constants too. Expressions read constants by name; the
console reads them as `project.constants`, and they can be changed only in `project.toml`.

- An element or a style keeps the name, so changing the value recolors, or resizes, everything
  that uses it. Undo puts the old value back.
- Removing a constant that is still used, or giving it a value of another type, turns each use
  into its last value, and a message says how many there were. Undo brings the name back.
- A name follows the rules of element names, so words the console already uses, such as
  `origin`, are not allowed. A constant cannot be named like a standard color, such as `red`, or
  `none`.
- A bare list such as `[100, 200]`, a table with a key other than `color`, `point` or `dash` (or
  more than one), and a color that is not a color are reported, and the entry is skipped.

## Creating a project

`fairyflow open` on a folder without a project asks before creating one, and asks for a theme:

- **light** (the default): a white background with black shapes, outlines and text, and code
  highlighting meant for a light background;
- **dark**: a dark background with white text.

Without a terminal, pass `--yes` to create the project without asking. `--theme dark` or
`--theme light` picks the theme without asking.

A new `project.toml` holds the five built-in styles of its theme, and shows every other option as a
comment, with a line or two on what it does, so uncomment what you need. The editor keeps these
comments when it rewrites the file. Existing projects do not get them.

## Problems

A setting the editor does not know, such as a misspelled key, is reported in Problems, and the rest
of the file still applies. So are:

- a `[defaults]` or `[colors]` table (styles and constants replace them);
- a constant that cannot be read;
- a style property that is unknown or has a value it cannot take;
- a style that names no constant of the right type, such as a text constant used as a color
  (write it as `{ color = "…" }`);
- a `base` that names no style, forms a cycle, or is set on a built-in style;
- a missing built-in style (the editor's built-in values are used);
- an element naming a style the project does not define (it is drawn with its built-in style, and
  defining the style fixes it).

Only the key concerned is ignored. A color name that cannot be used is drawn magenta, and a number
or dash that cannot be used is inherited instead.

## Scene files

Scene files are written by the editor and are not meant to be edited by hand; the element tree is
the human view. They are still friendly to version control:

- one JSON file per scene, named after the scene;
- stable key and element order, so saving an unchanged scene changes nothing;
- whole milliseconds for times and rounded coordinates, so there is no float noise in diffs;
- a schema version, so older projects open in newer versions.

An element writes the name of its style, unless it is the built-in one of its kind, and only the
appearance properties set on the element itself:

```json
"style": "connector",
"stroke_width": 6
```

A gradient fill, on an element or as a keyframe's value, is written the same way as in a style:

```json
"fill": { "linear": { "angle": 90, "stops": [[0, "#ff6347ff"], [0.4, "accent"], [1, "#ffd700ff"]] } }
```

## Changes on disk

When a scene file or `project.toml` changes on disk while the editor is open (a `git checkout`, a
pull, a hand edit), the editor loads it as a change you can undo. Image files reload too, but are
never part of undo.

A change to a style or a constant restyles every element that uses it, without changing the scene
files.

## Fonts

All font settings live under `[fonts]`:

```toml
[fonts]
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
- The built-in `text` style uses `sans-serif` and `code` uses `monospace`, so these two aliases
  decide what most text looks like.
- An alias to a font that is not found is reported, and the system's choice is used.
- With `FAIRYFLOW_SYSTEM_FONTS=0` the editor uses only the project's fonts, which is how the
  documentation's pictures look the same on any machine.

## What to commit

Commit `project.toml`, `scenes/`, `assets/`, `prologue.py` and the modules it imports. Whether to
commit `.history/` is up to you: it is convenient across machines, and nothing ever runs from it.
`pyrightconfig.json`, from [`project.setup_code_editor()`](prologue.md#your-code-editor), holds a
path on your computer, so it is best left out.

To hand the talk to someone who does not use git, [export](export.md) it to a single `.ffpkg`
file, which embeds every image and font, or to a PDF.
