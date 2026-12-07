# Writing FairyFlow's documentation

This is for people who write FairyFlow's documentation. Pages are Markdown in `docs/`, built with
[Zensical](https://zensical.org) from `zensical.toml`. Pictures of slides and of the editor are never
made by hand: they are generated from the examples in the pages, by the real editor, every time the
site is built.

## Commands

Run from the repository root after `scripts/dev_install.sh`:

```bash
uv run fairyflow-docs serve          # preview with live reload
uv run fairyflow-docs build          # build the site into site/
uv run fairyflow-docs check          # run every example and check the API docstrings
uv run fairyflow-docs check docs/guides/shapes.md   # only some pages
uv run fairyflow-docs check --no-cache              # run everything again
```

`check` is part of `scripts/check.sh`. It reports each failing example as
`docs/<page>:<line>: example <n>: <stage>: <message>`, then counts the TODO markers per page and
the public console names without a docstring. Add `--verbose` to see each example as it runs, and
`--jobs N` to change how many editors run at once.

Screenshots need Playwright's chromium, installed once with
`npm --prefix web run playwright -- install chromium`.

## Three kinds of code block

### Slide examples: `fairyflow`

````markdown
```fairyflow
title = Text("<text size='96'>Hello</text>")
title.center_on_slide()
```
````

The block runs as one console cell in a fresh project: 1920×1080, one empty scene called `intro`,
and the DejaVu fonts from `docs/fonts/`, so pictures look the same on every machine. The page then
shows the code and a picture of the scene.

| Option | Example | Effect |
|---|---|---|
| `show` | `show="cues"` | Which moments to show, side by side (see below). The default is `final` |
| `animate` | `animate`, `animate="2-3"` | A frame player over all segments or a range |
| `video` | `video` | Reserved for long sequences. For now it shows the frame player, as `animate` does |
| `width` | `width="640"` | Picture width in pixels. The default is 960 |
| `prologue` | `prologue="callout.py"` | Use `docs/assets/samples/callout.py` as the project's `prologue.py` |
| `position` | `position="top"` | Pictures above the code |
| `hl_lines`, `linenums`, `title` | `hl_lines="2 3"` | As for any code block |

**Moments** for `show`, separated by commas:

| Moment | Picture | Label |
|---|---|---|
| `final` | The end of the last segment | none |
| `cues` | The end of every segment, where playback pauses | Cue 1, Cue 2 · name, … |
| `2` or `reveal` | The end of segment 2, or of the segment ending at the cue `reveal` | Cue 2 · reveal |
| `2@0.5` | Segment 2, half a second in | Segment 2, 0.5 s |

An `animate` example renders every frame of its segments at 24 frames per second. The page shows a
player with Back, Play and Next that behave like the editor's playback, and shows the pictures at
each cue to readers without JavaScript.

### Editor screenshots: `fairyflow-shot`

````markdown
```fairyflow-shot typed="sel.x = 10" crop="console"
box = Rect(x=200, y=200)
box.select()
```
````

The block runs the same way, then headless chromium opens the editor at 1920×1080 in its default
dark theme and takes a screenshot. Set the editor's state with ordinary commands in the block:
`scene.open()` for the scene, `.select()` for the selection, `playhead.go(segment, seconds)` for the
playhead.

| Option | Example | Effect |
|---|---|---|
| `typed` | `typed="scene.find(lambda e: e.x > 960)"` | Typed into the console but not run, so its dry-run glow shows |
| `crop` | `crop="timeline"` | Only one area: `canvas`, `console`, `timeline`, `tree`, `properties`, `strip` or `scenes` |
| `show_code` | `show_code="false"` | Show only the picture |
| `width` | `width="960"` | Scale the screenshot. The default is 1920 |

Use single quotes inside `typed`, since the option itself is in double quotes.

### Illustrative snippets

Any other language (`python`, `toml`, `bash`) is highlighted and never run. Use `python` for
commands that need an earlier state, refer to elements by ID across commands, open Krita, or are
otherwise not runnable on their own.

## Rules for examples

- **Every block is self-contained.** Element IDs become console names only from the next command on,
  so within a block use the values constructors return (`box = Rect()`, not `rect1`).
- **Sample files.** Write `assets/<file>` for a file in `docs/assets/samples/`, and it is copied
  into the example's project.
- **No external programs and no prompts.** Call `Drawing(..., open=False)`; a block that tries to
  start Krita or another program fails. The project of a `prologue=` file is trusted automatically.
- **Statements match the current release.** If something is not built yet, say so with a TODO
  marker rather than describing it as if it worked.

## TODO markers

Unfinished or unsettled parts use one form, an admonition of type `todo`:

```markdown
!!! todo "Highlight properties"
    Dimming lines as keyframable properties is planned.
```

Pages for features that are not built yet open with `!!! todo "Planned for M<n>"`. To list every
marker, run `grep -rn '!!! todo' docs`, or look at the summary `fairyflow-docs check` prints.

## Generated files

- `docs/assets/generated/` holds the pictures, one folder per example, named by a hash of the
  example, its options, the sample files it uses, the docs tooling and the installed editor. When
  any of these changes, the example runs again; otherwise its pictures are reused.
- `docs/reference/` holds the API reference, generated from the console's docstrings on every
  build by `src/fairyflow_docs/reference.py`. To change an entry, edit its docstring under
  `python/fairyflow/console/` (a slot's text is in its class's `__slots__` dict). The page layout,
  the notes for names without a docstring and the expression language page are in
  `console_pages()`. `fairyflow-docs check` fails when a console name, an `ff` member or a class
  of `python/fairyflow/__init__.pyi` has no entry, or an entry has no text.
- Both, and `site/`, are ignored by git and never committed.

## Publishing (planned)

A CI job will build the site and publish it on GitHub Pages. It will set `FAIRYFLOW_DOCS_BASE_URL`
to the site's path (such as `/fairyflow`) so generated pictures load under that prefix.
