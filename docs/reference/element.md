::: fairyflow.Element
    options:
      heading_level: 1
      members: false
      summary: false

## Identity and editing

Names, the scene it is in, and editing the element as a whole.

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - id
        - name
        - full_name
        - kind
        - scene
        - select
        - copy
        - cut
        - copy_to
        - duplicate
        - delete

## Position and size

Where the element is and how large, and moving it. Positions are in slide pixels.

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - x
        - y
        - w
        - h
        - pos
        - origin
        - rotation
        - scale
        - pivot
        - move
        - place
        - center_on_slide
        - align_to
        - align_self
        - expand

## Edges and anchors

Points and lines of the element's box on the slide, for reading and for expressions such as `label.left = box.ref.right + 20`.

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - left
        - right
        - top
        - bottom
        - center_x
        - center_y
        - center
        - top_left
        - top_right
        - bottom_left
        - bottom_right
        - left_center
        - right_center
        - top_center
        - bottom_center
        - point

## Look

Fill, outline and opacity of shapes, and the style the element takes them from.

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - opacity
        - fill
        - stroke
        - stroke_color
        - stroke_width
        - dash
        - dash_offset
        - line_cap
        - corner_radius
        - style
        - overrides
        - inherit

## Text, code and math

The content and font of text, code and math elements, and parts of them to point at. See [Text](../guides/text.md), [Code](../guides/code.md) and [Math](../guides/math.md).

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - markup
        - source
        - language
        - theme
        - rich
        - font
        - size
        - weight
        - italic
        - color
        - ascent
        - baseline
        - tag
        - line
        - lines
        - arrow_to

## Paths and arrows

Nodes, ends and heads of paths, lines and arrows. See [Paths and arrows](../guides/paths-arrows.md).

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - nodes
        - closed
        - start
        - end
        - x2
        - y2
        - start_head
        - end_head
        - insert_node
        - delete_node

## Images

See [Images](../guides/images.md).

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - path
        - stretch
        - edit

## Groups and layout

The children of groups, rows and columns, and the element's place among its siblings. See [Groups](../guides/groups.md) and [Layout](../guides/layout.md).

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - children
        - descendants
        - parent
        - index
        - direction
        - align
        - gap
        - padding
        - reserve
        - vars
        - add
        - add_item
        - remove
        - move_child
        - ungroup
        - send_backward
        - send_forward
        - send_to_back
        - send_to_front

## Zoom

A group, row or column magnifying its children inside its box. See [Zoom](../guides/zoom.md).

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - zoom
        - focus
        - zoom_clip
        - zoom_to
        - zoom_out

## Components

Members of a placed component. See [Programmable components](../guides/components.md).

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - generator
        - params
        - ports
        - outputs
        - stale
        - regenerate

## Lifetime and reveals

In which segments the element exists, and how it appears and disappears. See [Animation](../guides/animation.md).

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - born
        - dies
        - alive
        - always
        - born_here
        - fade_in
        - fade_out
        - wipe_in
        - wipe_out
        - clip
        - clip_left
        - clip_top
        - clip_right
        - clip_bottom
        - reveal
        - hide

## Keyframes and expressions

Animating properties with keyframes, and binding them to expressions. See [Animation](../guides/animation.md) and [Expressions](../guides/expressions.md).

::: fairyflow.Element
    options:
      show_root_heading: false
      heading_level: 3
      members:
        - key
        - keys
        - clear_key
        - clear_keys
        - ease_keys
        - shift_keys
        - stretch_keys
        - ref
        - definition
        - unbind
