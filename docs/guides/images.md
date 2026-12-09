---
icon: lucide/image
---

# Images and drawings

**Reference:** [`Image()`](../reference/constructors.md#fairyflow.Image), [`Drawing()`](../reference/constructors.md#fairyflow.Drawing)

## Images

PNG, SVG and Krita (`.kra`) files can be placed on a slide:

```fairyflow
Image("assets/photo.png", x=160, y=200, w=480)
Image("assets/shape.svg", x=760, y=200, w=400)
Image("assets/fairy.kra", x=1260, y=200, w=480)
```

`path` is relative to the project folder, or absolute, so shared logos and diagrams can live
outside the project. With neither `w` nor `h` an image keeps its own size; with one of them it keeps
its aspect ratio; with both, the image keeps its proportions and is drawn as large as fits inside
the box, centered. The box is still `w`×`h`, so the selection outline and clicks cover the empty
bands. To fill the box exactly, distorting the image, set `stretch`:
`photo = Image("assets/photo.png", x=160, y=600, w=300, h=300)` then `photo.stretch = True`.
A size that is not stored is *automatic*: it follows the other size and the image's proportions.
Make one automatic with `photo.w = None`, or with **Make automatic** in the row menu of `w` or `h`
(also offered as a link under a plain size when the other size is bound to an expression). Undo
puts the number back. A rectangle or an ellipse always has both sizes. The Image tool places an
image at its own size, with neither.
SVG files are drawn as a flat picture, and a Krita file shows its merged image.

An image used in several scenes is loaded once.

## Reloading

Images reload by themselves when another program saves them, wherever the file is. A reload is not
an undo step, and undo never changes an image file. While a file is missing or broken, the slide
keeps its last good version and the top bar's warning count says why.

## New drawings

A new drawing is an empty `assets/<name>.kra`, placed in the middle of the slide and opened in
Krita. Paint, save, and the drawing updates on the slide, where it moves, appears and animates like
any image.

!!! console

    ```python
    bird = Drawing("bird")                    # 400×300, centered, opened in Krita
    cloud = Drawing("cloud", w=200, h=120, x=100, y=80, open=False)
    cloud.edit()                              # open it in Krita again
    ```

!!! editor

    **New drawing** in the toolbar asks for a name and a size. To open a drawing in Krita again,
    double-click it, or choose **Open in Krita** in the Properties panel.

    ```fairyflow-shot crop="auto" show_code="false"
    pass
    --- gui
    mark button "New drawing" 1 "New drawing"
    ```

The file has two pixels per slide unit, so it stays sharp. A taken file name gets a number
(`bird2.kra`), and no file is ever overwritten. Clicks pass through the transparent parts of an
image, so pick an empty drawing in the element tree.

## External editors

Krita opens `.kra` and `.png` files, and Inkscape opens `.svg`. A project can choose others, as a
program name or a program with its arguments, in `project.toml`:

```toml
[editors]
svg = "inkscape"
kra = ["flatpak", "run", "org.kde.krita"]
```

or from the console: `project.editors = {"svg": "inkscape"}`. A program named this way can run
anything, so the editor asks before starting it the first time. Answers are kept on your computer in
`~/.config/fairyflow/allowed-editors.toml`, outside the project.

Krita installed as a snap can only open files in your home folder (not hidden folders) and on
removable drives, and the editor says so instead of starting it.

!!! todo "Layers"
    Only a Krita file's merged image is read. Using its layers as separate elements may come later.
