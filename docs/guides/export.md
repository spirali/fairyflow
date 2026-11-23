---
icon: lucide/package
---

# Export

!!! todo "Planned for M8"
    This page describes features that are not built yet.

Export and the player match FairyFlow's feature set, and come after the MVP.

## Formats

| Format | Purpose | When |
|---|---|---|
| Single-file package + native player | Presenting | M8 |
| PDF, one page per cue | Handouts, organizers | M8 |
| MP4 video | Recordings | Later |
| Self-contained HTML (WASM player) | Playing on any machine without installing anything | Later |

## Packages

A package embeds everything a talk needs: images, linked external files and the fonts it uses. The
player is a standalone program and never needs Python. Functions registered from `prologue.py` run
when the package is made: export bakes their results, and the player plays from those.
Component generators (`@ff2.component`) are not involved at all: a component's children are stored
in the scene, so the package carries them like any other element.

```bash
ff2 export my_talk talk.ff2pkg     # illustrative; the command is not final
ff2-player talk.ff2pkg
```

!!! todo "Command names"
    The export command, its options and the package's file extension are not decided.

## PDF

One page per cue: the slide as it is when playback pauses. Useful for handouts and for organizers
who want slides in advance.

!!! todo "Font subsetting"
    Embedding only the glyphs a talk uses may come later.
