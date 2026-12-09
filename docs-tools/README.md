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
uv run fairyflow-docs check          # run every example and check the API reference
uv run fairyflow-docs api            # only check the API reference
uv run fairyflow-docs check docs/guides/shapes.md   # only some pages
uv run fairyflow-docs check --no-cache              # run everything again
```

`check` is part of `scripts/check.sh`. It reports each failing example as
`docs/<page>:<line>: example <n>: <stage>: <message>`, then counts the TODO markers per page and
lists what is wrong with the API reference. Add `--verbose` to see each example as it runs, and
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
| `show_code` | `show_code="false"` | Show only the pictures, such as a finished result before the steps that build it |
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
| `crop` | `crop="timeline"` | Only one area: `canvas`, `console`, `timeline`, `tree`, `properties`, `strip` or `scenes`, widened to take in any marks. `auto` crops to the marks alone |
| `show_code` | `show_code="false"` | Show only the picture |
| `width` | `width="960"` | The width the screenshot is shown at. The default is 1920. It is taken at twice that, so it stays sharp on high-density screens |

Use single quotes inside `typed`, since the option itself is in double quotes.

#### GUI steps

After a `--- gui` line, a block lists what to do in the editor's window before the picture is
taken, one step per line. The code above the line runs first, as usual; the steps are never
shown on the page.

````markdown
```fairyflow-shot crop="properties" show_code="false"
Rect(fill="tomato").select()
--- gui
click tab "Style"
select combobox "fill mode" gradient
mark combobox "fill mode" 1 "Switch the fill to gradient"
shot "Switch the fill to a gradient"
click testid:swatch-fill_stop_2
mark testid:color-picker 2 "Pick the stop's color"
```
````

| Step | Does |
|---|---|
| `click ELEMENT`, `hover ELEMENT` | Clicks or hovers it |
| `select ELEMENT VALUE` | Picks an option of a `<select>` |
| `fill ELEMENT "text"` | Types into a field; add `press Enter` to commit it |
| `press KEY` | Presses a key, such as `Enter`, `Escape` or `Control+z` |
| `mark ELEMENT [NUMBER] ["label"]` | Outlines it in the next picture, with a numbered badge and a label with an arrow |
| `shot ["caption"]` | Takes a picture now, with the marks so far. A block ending in other steps takes one more at the end |

An ELEMENT is one of:

- a role and its accessible name, exactly: `button "Add stop"`, `tab "Style"`,
  `combobox "fill mode"` (also `checkbox`, `link`, `menuitem`, `option`, `slider`, `textbox`)
- `label "…"` or `text "…"`: by its label or its exact text
- `testid:NAME`: by its `data-testid`
- `region:AREA`: one of the areas `crop` takes

The callouts' numbers and labels become the picture's alt text.

Each step waits up to five seconds for its element to show, and a step whose element is missing or
matches several fails the block with a `capture` error naming the step. Several shots appear side by
side, numbered. Labels sit outside the editor area their element is in, towards the middle of the
window, so `crop` an area and let the marks widen it. Menus and popovers open outside their area:
mark them, or they may be cut off. A native `<select>` list never shows in a screenshot; mark the
picker itself.

### Illustrative snippets

Any other language (`python`, `toml`, `bash`) is highlighted and never run. Use `python` for
commands that need an earlier state, refer to elements by ID across commands, open Krita, or are
otherwise not runnable on their own.

## Console and editor boxes

When a page shows one task both ways, put each way in its box, console first. The boxes are
introduced to readers in `docs/getstarted.md` ("Console and editor boxes"), so use them the same
way everywhere:

````markdown
!!! console

    `gradient()` takes colors spread evenly…

    ```fairyflow
    Rect(fill=gradient("tomato", "gold"))
    ```

!!! editor

    On the Style tab, the fill row's mode picker…

    ```fairyflow-shot crop="properties" show_code="false"
    Rect(fill="tomato").select()
    --- gui
    click tab "Style"
    mark combobox "fill mode" 1 "Switch the fill to gradient"
    ```
````

- Text that holds for both ways (what a gradient is, what `angle` means) stays outside the boxes.
- Inside a box, only what is specific to that way: the commands, or the controls and a screenshot.
- Where only one way exists, use one box, or none: a page about the console needs no `console` box.
- Skip editor screenshots of what is obvious, such as a swatch opening a color picker; picture
  where things are, not every click.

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
- `site/` is the built site.
- Both are ignored by git and never committed.

## The API reference

The pages in `docs/reference/` are written by hand, but their entries come from the type stub
`python/fairyflow/__init__.pyi`, which [mkdocstrings](https://mkdocstrings.github.io/python/)
reads without running any code. A page is a title, a few sentences and directives:

```markdown
::: fairyflow.Element
    options:
      heading_level: 1
```

A directive for the whole module, `::: fairyflow`, shows only the names listed under
`members:`, as `constructors.md`, `names.md` and `ff.md` do. The shared options are in
`zensical.toml`.

`element.md` shows its class in parts, one per topic: a first directive with the class heading
and `members: false`, then a `## Section` heading and a directive with `show_root_heading: false`,
`heading_level: 3` and a `members:` list for each topic. The template override in
`templates/python/material/class.html.jinja` keeps the class docstring out of the parts. A new
member of `Element` must be added to one of the lists, or the check fails.

To change an entry, edit its docstring under `python/fairyflow/console/` (a slot's text is in its
class's `__slots__` dict), then regenerate the stub with `uv run python scripts/gen_stubs.py`.
Types of properties and the docstrings of top-level values such as `scene` are in that script.
The first sentence of a docstring is its summary in the tables at the top of a page.

`fairyflow-docs check` (and `fairyflow-docs api`, which CI runs before building the site) fails
when a console name, an `ff` member or a class of the stub is on no page, when a page shows a
name twice, when a member of a class shown in parts is in no part or in two, when something shown has no
docstring, or when the expression language page does not link to one of its functions.

## Pages that tests check against the code

Two hand-written pages are compared with the code by tests, which fail when they disagree:

- `docs/shortcuts.md`: `web/src/app/shortcutsDoc.test.ts` presses every key with every set of
  modifiers in several editor states and checks that the Editor, Playback and Timeline tables
  list each key the editor handles, and no key it does not. Keys other components handle (the
  console, the present window, the player) are not checked.
- `docs/reference/expressions.md`: `tests/python/test_expression_language_doc.py` checks that
  the Members table lists every member the expression language types (`member_type()` in
  `crates/core/src/expr/scope.rs`), and binds every listed name and member in a real editor.

## Publishing (planned)

A CI job will build the site and publish it on GitHub Pages. It will set `FAIRYFLOW_DOCS_BASE_URL`
to the site's path (such as `/fairyflow`) so generated pictures load under that prefix.
