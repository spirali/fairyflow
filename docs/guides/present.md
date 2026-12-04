---
icon: lucide/presentation
---

# Present

**Present** in the top bar opens the talk in its own window, so you can check how it looks and
plays, as the audience will see it, without exporting anything first.

## Starting

Presenting starts just before the playhead's segment, in the current scene: at the end of the
previous segment, where Back would land, so the first Next plays the playhead's segment. In the
first segment, that is the scene's start. The Present
button is a split button. The arrow beside it chooses where to present; choosing only changes what
the main part does, and its label says which is chosen:

| Option | Main button | Presents in |
|---|---|---|
| Browser, from current segment (the default) | **Present** | A browser window |
| Native player, from current segment | **Present in player** | The [native player](#in-the-native-player) |

Presenting has no keyboard shortcut. If the browser window is already open, it is reused and moves
to the new start. On Wayland, move the window to the screen you want yourself, then make it full
screen. The sections below describe the browser window unless they say otherwise.

## In the native player

**Present in player** exports the talk as it is now to a temporary package, as
[export](export.md) does, and opens it in the player, with the
[player's keys](export.md#play-a-package). The same things that stop an export, such as a missing
image or a failing function, stop it here, and the editor says why. The player does not follow
later edits: press the button again, and a new player replaces the old one. Closing the editor
leaves the player open.

## In the window

The window shows only the slide, fitted on black. It plays with the editor's playback rules and
carries on from scene to scene:

| Key | Action |
|---|---|
| Right, Page Down, Space, Enter | Next: play to the next cue; at the end of a scene, show the next scene |
| Left, Page Up | Back: play the last segment in reverse; again within a second, jump to its start. At the start of a scene, show the end of the previous one |
| Home / End | The start or the end of the current scene |
| F, F5, F11 | Full screen on and off (F5 never reloads the window) |
| Esc | Leave full screen; outside it, close the window |

The window always shows the project as it is now: change something in the editor and it appears in
the window at once. Presenting changes nothing in the project, the editor's playhead or its
selection, and it is not an undo step. Closing the editor closes the window.

## Giving the talk

To give the talk without the editor, [export it and play the package](export.md#play-a-package).
The player has these playback rules, and a twin view with a projector window and a presenter
window (from the command line).

!!! todo "Extras"
    Speaker notes, a presenter timer, a blackout key and a laser pointer come later.
