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
schema_version = 3
resolution = [1920, 1080]
scenes = ["intro", "results"]   # the order of the talk
font_paths = ["../fonts"]       # relative to the project, or absolute

[defaults]
background = "#14151fff"
fill = "#968ae0ff"
stroke = "#ffffffff"            # optional; used when an outline width is set
stroke_width = 0
corner_radius = 0
font = "DejaVu Sans"
code_font = "DejaVu Sans Mono"
syntax_theme = "base16-ocean.dark"
text_color = "#ffffffff"
text_size = 48

[editors]
svg = "inkscape"                # opens .svg images from "Open in"
```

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

## Scene files

Scene files are written by the editor and are not meant to be edited by hand; the element tree is
the human view. They are still friendly to version control:

- one JSON file per scene, named after the scene;
- stable key and element order, so saving an unchanged scene changes nothing;
- whole milliseconds for times and rounded coordinates, so there is no float noise in diffs;
- a schema version, so older projects open in newer versions.

## Changes on disk

When a scene file or `project.toml` changes on disk while the editor is open (a `git checkout`, a
pull, a hand edit), the editor loads it as a change you can undo. Image files reload too, but are
never part of undo.

## Fonts

The project lists font folders in `font_paths`, in addition to the system's fonts, so fonts do not
have to be copied into every project.

## What to commit

Commit `project.toml`, `scenes/`, `assets/` and `prologue.py`. Whether to commit `.history/` is up to
you: it is convenient across machines, and nothing ever runs from it.

!!! todo "Export"
    Packaging a talk into a single file, with every asset and font embedded, comes with
    [Export](export.md).
