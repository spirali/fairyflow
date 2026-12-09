---
icon: lucide/keyboard
---

# Keyboard shortcuts

## Editor

| Key | Action |
|---|---|
| V, N | Select tool, node tool |
| R, E, L | Rectangle, ellipse and line tools |
| A, P | Arrow tool, pen (path) tool |
| T, C, M, I | Text, code, math and image tools |
| A tool's key twice, or Shift+click its button | Keep the tool after each element (Esc or V releases it) |
| Shift while drawing | Square, circle, or a line at 45° steps |
| Shift while resizing an image from a corner | Change its proportions (they are kept otherwise) |
| Shift while dragging over a row or column | Drop on top instead of into it |
| Drag from an empty part of the slide | Select everything the box touches |
| Alt+drag | Move the selection from anywhere on the slide |
| Alt while dragging a box | Select only what lies fully inside the box |
| Shift while dragging a box | Add to the selection |
| Ctrl+G | Group menu: Group, Wrap in column, Wrap in row, Arrange in grid |
| Ctrl+K | Command palette: every action by name, see below |
| Delete | Delete the selection, or the scene when the scene list is focused. In the node tool, delete the selected nodes |
| Ctrl+Z, Ctrl+Shift+Z | Undo, redo |
| Ctrl+N | Add a scene |
| Ctrl+D | Duplicate the selected elements; with the scene list focused or nothing selected, duplicate the scene |
| Ctrl+Shift+D | Duplicate the scene together with its console history, so its earlier cells come along |
| Ctrl+C, Ctrl+X, Ctrl+V | Copy, cut and paste the selected elements, within or between scenes |
| Ctrl while dragging selected elements | Drag copies and leave the originals in place |
| Ctrl+], Ctrl+[ | Send the selection forward or backward in painting order (the physical bracket keys) |
| Ctrl+Shift+], Ctrl+Shift+[ | Send the selection to the front, or to the back |
| Drag a row in the element tree | Reorder it: between rows, onto a group, or out of a group |
| F2 | Rename the selected scene or element |
| Alt+Up, Alt+Down | Move the scene |
| Esc | Cancel a drag, or go back to the select tool. With the pen, finish the path open. In the node tool, go back to the select tool. While picking an element on the canvas, stop picking. In a new text or code element, keep what was typed. With the slide selected, select nothing |
| Enter | With the pen, finish the path open. With a path selected, switch to the node tool; with a text, code or math element selected, edit it in the Text tab |
| Double-click | On a path, switch to the node tool; on a text, code or math element, edit it in the Text tab |
| Z | Switch the canvas between the slide as played and the flat view, which draws zoom groups and the slide camera unzoomed with their camera as a frame |
| S | In the node tool, switch the selected nodes between smooth and corner |
| Ctrl+S | Save, in the project settings or prologue editor |
| Ctrl+T or Alt+T | Wrap the selected words in a tag, in the text editor |
| B, Shift+B | Make the selection appear in this segment, with or without a fade |

## Console

| Key | Action |
|---|---|
| Enter | New line |
| Shift+Enter or Run | Run the cell and clear it |
| Ctrl+Enter | Run the cell and keep it |
| Tab | Complete IDs, names and members |
| Ctrl+C or Stop | Interrupt the running command |
| Ctrl+R | Search this scene's cells. Enter puts one in the input without running it |
| Up | On an empty cell, step back through earlier cells |

## Playback

| Key | Action |
|---|---|
| Space | Play the segment |
| Right / Left | Next: play to the next cue. Back: play the last segment in reverse. Back again jumps |
| PgUp / PgDn | Previous or next segment |
| Home / End | Segment start or end |
| `[` / `]` | Previous or next keyframe |
| `,` / `.` | One frame back or forward. With Shift, ten |

## Timeline

| Key | Action |
|---|---|
| Click, Shift+click, drag on empty track area | Select keys |
| Drag a key | Move the selected keys; with Shift, snap to frames only. Esc cancels |
| Delete or Backspace | Delete the selected keys |
| Double-click a track | Add a key holding the value there |
| Alt+drag a stretch bar | Stretch the selected keys about the other end |
| Ctrl+wheel, Shift+wheel | Zoom about the pointer, scroll sideways |
| Wait, Remove time buttons | Insert or remove the set amount of time at the playhead (no key) |

## Present window

Presenting starts from the Present button, which has no shortcut.

| Key | Action |
|---|---|
| Right, Page Down, Space, Enter | Next |
| Left, Page Up | Back; again within a second, jump to the segment start |
| Home / End | Start or end of the current scene |
| F, F5, F11 | Full screen on and off |
| Esc | Leave full screen; outside it, close the window |

## Player

The player of an exported package ([Export and play](guides/export.md)). The keys work in either
window of twin view.

| Key | Action |
|---|---|
| Right, Page Down, Space, Enter | Next |
| Left, Page Up | Back; again within a second, jump to the segment start |
| Home / End | The talk's first and last stop |
| Ctrl+Home / Ctrl+End | The current scene's start and end |
| Shift+Page Down / Shift+Page Up | The next or previous scene's start |
| F5, F11 | Full screen on and off, for the focused window |
| Esc | Leave full screen (it never quits) |
| Q or Ctrl+Q, twice within 2 s | Quit |

!!! note "Command palette"
    The command palette (Ctrl+K) lists the tools, copy and paste, layout actions (group, wrap in a
    row or column, grid, expand, stagger births), components (regenerate, update stale), variables,
    and project actions such as **Project settings**, **Edit prologue** and **Trust project code**.
