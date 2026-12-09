# Expression language

What an expression can use: names, members, operators and functions.

Expressions are what a property is bound to: typed after `=` in the properties panel, given to
`expr("...")`, or built from `.ref` values in the console. They are a small language of their own,
evaluated the same way in the editor, exports and the player. See [Expressions](../guides/expressions.md)
for how to use them.

## Values and operators

Numbers, points such as `(10, 20)`, colors such as `"#ff8800"`, text in quotes, `true` and
`false`. Operators: `+ - * / %`, comparisons `== != < <= > >=`, and `and`, `or`, `not`.
Points add and subtract, and multiply or divide by a number.

## Names

| Name | What it is |
|---|---|
| `title`, `card.title` | An element by name, and a child through its group. A bare name is looked up in the enclosing groups, then the scene. |
| `ids.rect3` | Any element by its ID, wherever it is in the scene. |
| `self`, `parent` | The element the expression belongs to, and its group. |
| `slide` | The slide's own box. |
| a constant's name | A constant from `project.toml`. See [Project files](../guides/project-files.md#constants). |
| a variable's name | A variable of an enclosing group or the slide. See [Variables](../guides/variables.md). |
| `fill`, `rel(f)` | For `w` and `h`: the parent's whole content box, and a fraction of it. |
| `scene.step`, `scene.steps`, `scene.progress` | Where playback is in this scene: the step (segment) from 0, how many there are, and 0 to 1 through the scene. |
| `deck.scene`, `deck.scenes`, `deck.step`, `deck.steps`, `deck.progress` | The same over the whole presentation. See [Steps and progress](../guides/expressions.md#steps-and-progress). |

## Members of an element

| Member | What it is |
|---|---|
| `x y w h pos` | Position and size; `pos` is the position as a point. |
| `left right top bottom center_x center_y` | Edges and middle lines. |
| `center top_left top_right bottom_left bottom_right left_center right_center top_center bottom_center` | Anchors, as points. |
| `point(fx, fy)` | The point at fractions of the box: `point(0.5, 1)` is the bottom center. |
| `edge_toward(p, gap)` | Where a line toward the point `p` leaves the outline, `gap` beyond it. |
| `rotation scale_x scale_y opacity` | Rotation in degrees, the scale on each axis, and opacity from 0 to 1. |
| `fill stroke_color` | The fill color and the outline's color. |
| `stroke_width dash_offset` | The outline's width, and how far along its dash pattern it starts. |
| `clip_left clip_top clip_right clip_bottom` | How much of each side is cut away, from 0 to 1. |
| `zoom focus` | Of a group: how much its children are magnified, and the point of its content drawn at the centre of its box. Of the slide (`scene.zoom`, `scene.focus`): its camera. |
| `content` | Of a group or the slide: its content box, inside the padding, with the members of a box. |
| `tag("name")`, `line(n)`, `lines(first, last)` | The box of a tag, of line `n`, or of lines `first` to `last`, of a text or code element. |
| `baseline ascent` | Of a math element: the y position of its baseline, and the distance from its top down to it. |
| `start end at(t) tangent(t)` | Of an open path or arrow: its ends, and the point and direction `t` of the way along. |
| `vars.name` | A variable of a group or the slide, such as `card.vars.count`. See [Variables](../guides/variables.md). |
| `params.name`, `ports.name`, `outputs.name` | Of a component. See [Programmable components](../guides/components.md). |
| `outputs.previous.name`, `outputs.at_end(n).name` | A component output at the end of the segment before, or of segment `n` (a number from 1 or a cue name). |

Members are in the reader's own coordinates, so a binding inside a group reads positions in
that group.

## Functions

Each function links to its entry on the [ff](ff.md) page, where the console offers it as
`ff.<name>()`.

| Kind | Functions |
|---|---|
| Angles | [`sin(a)`][fairyflow.sin], [`cos(a)`][fairyflow.cos], [`tan(a)`][fairyflow.tan], [`asin(x)`][fairyflow.asin], [`acos(x)`][fairyflow.acos], [`atan(x)`][fairyflow.atan], [`atan2(y, x)`][fairyflow.atan2], [`deg(radians)`][fairyflow.deg], [`rad(degrees)`][fairyflow.rad] |
| Numbers | [`sqrt(x)`][fairyflow.sqrt], [`pow(x, y)`][fairyflow.pow], [`abs(x)`][fairyflow.abs], [`floor(x)`][fairyflow.floor], [`ceil(x)`][fairyflow.ceil], [`round(x)`][fairyflow.round], [`min(a, b, *more)`][fairyflow.min], [`max(a, b, *more)`][fairyflow.max], [`clamp(x, low, high)`][fairyflow.clamp] |
| Points | [`polar(r, angle)`][fairyflow.polar], [`rotate(p, center, angle)`][fairyflow.rotate], [`distance(a, b)`][fairyflow.distance], [`length(p)`][fairyflow.length], [`normalize(p)`][fairyflow.normalize] |
| Blending | [`lerp(a, b, t)`][fairyflow.lerp], [`mix(a, b, t)`][fairyflow.mix] |

Three more choose and convert values:

| Function | Value |
|---|---|
| [`if(condition, a, b)`][fairyflow.if_] | `a` when `condition` holds, else `b`; only the chosen branch is evaluated. In the console it is `ff.if_()`. |
| [`str(value)`][fairyflow.str] | The value as text. |
| [`color(text)`][fairyflow.color] | The text as a color. |

An expression can also call a Python function registered with `@ff.function`; see
[Python functions](../guides/expressions.md#python-functions).
