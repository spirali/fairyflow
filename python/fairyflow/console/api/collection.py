"""Several elements at once, and the commands that act on them together."""

from __future__ import annotations

import json
import typing

from .. import checks, functions
from ..expr import ff

from ._common import _labelled, _union
from ._fields import RUNS, _shown_kind
from .members import _wipe_form
from .geometry import Part

if typing.TYPE_CHECKING:  # what `_LATE` hands over at run time, and names only annotations use
    from ._common import Context
    from .element import Element
    from .project import Slide
    from .scene import SceneRef
    from .timeline import _EASES, _segment_position


def _flatten_checked(member: str, elements) -> list[Element]:
    """Elements and collections mixed together, refusing anything else."""
    for item in elements:
        if not isinstance(item, (Element, Collection)):
            raise checks.wrong_type(member, "elements", "elements or collections", item)
    return _flatten(elements)


def _flatten(elements) -> list[Element]:
    """Accepts elements and collections mixed together."""
    flat: list[Element] = []
    for item in elements:
        if isinstance(item, Collection):
            flat.extend(item)
        else:
            flat.append(item)
    return flat


def _group(ctx: Context, scene: str, elements: list[Element], name) -> Element:
    if any(e._scene != scene for e in elements):
        raise ValueError("a group can only hold elements of its own scene")
    group = ctx.doc.group(scene, [e._id for e in elements], name)
    ctx.created.add((scene, group))
    ctx.counts["created"] += 1
    return Element(ctx, scene, group)


def _ungroup(element: Element, data: dict) -> Collection:
    ctx, scene = element._ctx, element._scene
    freed = ctx.doc.ungroup(scene, element._id)
    for child in freed:
        ctx.touch(scene, child, "moved")
    return Collection([Element(ctx, scene, child) for child in freed], ctx)


def _cell_origin(index: int, cols: int, rows: int, order: str) -> tuple[int, int]:
    """The (column, row) of the `index`-th cell, filling rows or columns first."""
    if order == "columns":
        return index // rows, index % rows
    return index % cols, index // cols


def _grid(ctx: Context, template: Element, cols: int, rows: int, gap, at, cell=None, order="rows") -> Collection:
    if cols < 1 or rows < 1:
        raise ValueError("a grid needs at least one row and one column")
    gx, gy = gap if isinstance(gap, tuple) else (gap, gap)
    _, _, w, h = template._box()
    w, h = cell if cell is not None else (w, h)
    cells = []
    for index in range(cols * rows):
        if index == 0:
            element = template
        else:
            copy = ctx.doc.duplicate_element(template._scene, template._id)
            ctx.created.add((template._scene, copy))
            ctx.counts["created"] += 1
            element = Element(ctx, template._scene, copy)
        col, row = _cell_origin(index, cols, rows, order)
        _place_box(element, at[0] + col * (w + gx), at[1] + row * (h + gy))
        cells.append(element)
    return Collection(cells, ctx)


def _id_key(element: "Element"):
    prefix = element._id.rstrip("0123456789")
    return (prefix, int(element._id[len(prefix):] or 0))


def _arrange(elements, cols: int, rows: int, gap, at, cell, order: str, by: str, member: str) -> Collection:
    """Arranges existing elements in a grid, writing ordinary positions (feature 010, R-08)."""
    if not elements:
        return Collection([], None)
    ctx = elements[0]._ctx
    for element in elements:
        parent = element.parent
        if parent is not None and _shown_kind(parent._data()) in RUNS:
            raise ValueError(
                f"{member}: {parent.id} places its children; take {element.id} out first"
            )
    boxes = {element: element._box() for element in elements}
    if by == "id":
        ordered = sorted(elements, key=_id_key)
    else:
        ordered = sorted(elements, key=lambda e: (boxes[e][1], boxes[e][0]))
    rows = max(rows, -(-len(ordered) // cols))
    if at is None:
        at = (min(b[0] for b in boxes.values()), min(b[1] for b in boxes.values()))
    w, h = cell if cell is not None else (
        max(b[2] for b in boxes.values()), max(b[3] for b in boxes.values())
    )
    gx, gy = gap
    for index, element in enumerate(ordered):
        col, row = _cell_origin(index, cols, rows, order)
        _place_box(element, at[0] + col * (w + gx), at[1] + row * (h + gy))
    return Collection(ordered, ctx)


def _free_name(ctx: Context, scene: str, stem: str) -> str:
    """`stem1`, `stem2`, …: the first name no element of the scene has."""
    taken = {name for name, _ in ctx.doc.element_names(scene)}
    n = 1
    while f"{stem}{n}" in taken:
        n += 1
    return f"{stem}{n}"


def _place_box(element: Element, left, top) -> None:
    """Puts the top left of an element's box at a point on the slide."""
    x, y, _, _ = element._box()
    px, py = element._ctx.doc.position(element._scene, element._id)
    element.place(px + left - x, py + top - y)


def _is_settable(name: str) -> bool:
    member = getattr(Element, name, None)
    return isinstance(member, property) and member.fset is not None


class Collection:
    """Several elements at once: `sel`, the result of `scene.find()`, and what generators return.

    Setting a member applies it to every element, such as `sel.fill = "red"`. Index it for one
    element (`sel[0]`), and iterate or take `len()` like a list. Build one yourself from elements
    and collections with `Collection(...)`, such as
    `Collection(e for e in scene.all_elements if e.kind == "text")`.
    """
    __slots__ = ("_elements", "_ctx")

    def __init__(self, elements=(), ctx: Context | None = None):
        if ctx is None:
            # Built by hand in the console, such as `Collection([a, b])`: check what was given.
            elements = _flatten_checked("Collection()", list(elements))
            ctx = elements[0]._ctx if elements else None
        self._elements = list(elements)
        self._ctx = ctx

    def __setattr__(self, name: str, value) -> None:
        if name.startswith("_"):
            object.__setattr__(self, name, value)
            return
        if not _is_settable(name):
            raise AttributeError(f"{name} cannot be set on a collection")
        for element in self._elements:
            setattr(element, name, value)

    def __getattr__(self, name: str):
        if not name.startswith("_") and _is_settable(name):
            raise AttributeError(
                f"a collection has no single {name}; read it from one element, such as sel[0].{name}"
            )
        raise AttributeError(f"a collection has no {name}")

    def find(self, predicate) -> "Collection":
        """The elements for which `predicate(element)` is true, such as
        `scene.find(lambda e: e.x > 960)`.
        """
        if not callable(predicate):
            raise checks.wrong_type(
                "Collection.find()", "predicate", "a function such as lambda e: e.x > 960", predicate
            )
        return Collection((e for e in self._elements if predicate(e)), self._ctx)

    def select(self) -> None:
        """Selects these elements on the canvas when the command finishes."""
        # An empty `Collection([])` holds no element to take the command from, and selecting it
        # still clears the selection.
        ctx = self._ctx or ff._ctx
        ctx.selection = [(e._scene, e._id) for e in self._elements]

    def inherit(self, *members: str) -> None:
        """Clears properties set on every element, so each takes them from its style again, as
        `Element.inherit()` does.
        """
        for element in self._elements:
            element.inherit(*members)

    @_labelled("Collection.move()")
    def move(self, dx, dy) -> None:
        """Moves every element by `dx`, `dy` slide pixels, as `Element.move()` does. An element
        whose expression reads where another of them is follows it, so it moves once.
        """
        checks.number("Collection.move()", "dx", dx)
        checks.number("Collection.move()", "dy", dy)
        scenes: dict[str, list[str]] = {}
        for element in self._elements:
            scenes.setdefault(element._scene, []).append(element._id)
        for scene, ids in scenes.items():
            self._ctx.doc.move_by(scene, ids, dx, dy)
            for element in ids:
                self._ctx.touch(scene, element, "moved")

    def delete(self) -> None:
        """Deletes every element."""
        for element in self._elements:
            element.delete()

    def duplicate(self, drawings="copy") -> "Collection":
        """Copies every element right after itself, as `Element.duplicate()` does, and returns the
        copies. Expressions among the elements follow their copies, and the copies are selected."""
        checks.drawings("Collection.duplicate()", "drawings", drawings)
        return Collection(_duplicate(self._ctx, self._elements, drawings), self._ctx)

    @_labelled("Collection.copy()")
    def copy(self) -> None:
        """Puts the elements on the editor clipboard, as `Element.copy()` does."""
        _copy_to_clipboard(self._ctx, self._elements)

    @_labelled("Collection.cut()")
    def cut(self) -> None:
        """Puts the elements on the editor clipboard and deletes them."""
        _cut(self._ctx, self._elements)

    @_labelled("Collection.copy_to()")
    def copy_to(self, scene, parent=None, drawings="copy") -> "Collection":
        """Copies the elements into `scene`, as `Element.copy_to()` does, and returns the copies."""
        copies = _copy_to(self._ctx, self._elements, scene, parent, drawings, "Collection.copy_to()")
        return Collection(copies, self._ctx)

    @_labelled("Collection.send_forward()")
    def send_forward(self) -> None:
        """Moves each element one place later among its siblings. Elements already last stay put
        without blocking the others, and the elements keep their order."""
        _reorder(self._ctx, self._elements, "forward")

    @_labelled("Collection.send_backward()")
    def send_backward(self) -> None:
        """Moves each element one place earlier among its siblings."""
        _reorder(self._ctx, self._elements, "backward")

    @_labelled("Collection.send_to_front()")
    def send_to_front(self) -> None:
        """Moves each element to the end of its parent, keeping their order."""
        _reorder(self._ctx, self._elements, "front")

    @_labelled("Collection.expand()")
    def expand(self) -> None:
        """Expands every element to fill its parent, as `Element.expand()` does."""
        for element in self._elements:
            element.expand()

    @_labelled("Collection.send_to_back()")
    def send_to_back(self) -> None:
        """Moves each element to the start of its parent, keeping their order."""
        _reorder(self._ctx, self._elements, "back")

    @_labelled("Collection.key()")
    def key(self, *names, **options) -> None:
        """Sets the same keyframes on every element. Takes the arguments of `Element.key()`, so
        `sel.key("x", at=0.3)` keys each element's own x at 0.3 s."""
        for element in self._elements:
            element.key(*names, **options)

    def _edit_keys(self, member: str, run) -> None:
        if not self._elements:
            raise LookupError(f"{member}: the collection is empty")
        if not sum(run(element) for element in self._elements):
            raise LookupError(f"{member}: no element has matching keyframes in that segment")

    @_labelled("Collection.shift_keys()")
    def shift_keys(self, by, *names, at=None, segment=None) -> None:
        """Moves keyframes of every element by `by` seconds. Takes the arguments of
        `Element.shift_keys()`; elements without matching keyframes are skipped."""
        member = "Collection.shift_keys()"
        by = checks.number(member, "by", by)
        self._edit_keys(
            member, lambda e: e._edit_keys(member, "shift", names, at, segment, amount=by * 1000, strict=False)
        )

    @_labelled("Collection.stretch_keys()")
    def stretch_keys(self, factor, *names, about=None, at=None, segment=None) -> None:
        """Scales keyframe times of every element. Takes the arguments of `Element.stretch_keys()`;
        elements without matching keyframes are skipped."""
        member = "Collection.stretch_keys()"
        factor = checks.positive(member, "factor", factor)
        if about is not None:
            about = checks.non_negative(member, "about", about)
        self._edit_keys(
            member,
            lambda e: e._edit_keys(member, "stretch", names, at, segment, amount=factor, about=about, strict=False),
        )

    @_labelled("Collection.ease_keys()")
    def ease_keys(self, ease, *names, at=None, segment=None) -> None:
        """Sets the easing of keyframes of every element. Takes the arguments of
        `Element.ease_keys()`; elements without matching keyframes are skipped."""
        member = "Collection.ease_keys()"
        checks.choice(member, "ease", ease, _EASES)
        self._edit_keys(member, lambda e: e._edit_keys(member, "ease", names, at, segment, ease=ease, strict=False))

    @_labelled("Collection.clear_key()")
    def clear_key(self, name: str, at=None, segment=None) -> None:
        """Removes keyframes of one property of every element. Takes the arguments of
        `Element.clear_key()`."""
        for element in self._elements:
            element.clear_key(name, at=at, segment=segment)

    @_labelled("Collection.clear_keys()")
    def clear_keys(self, *names, at=None, segment=None) -> None:
        """Removes keyframes of every element. Takes the arguments of `Element.clear_keys()`;
        elements without matching keyframes are skipped."""
        member = "Collection.clear_keys()"
        self._edit_keys(member, lambda e: e._edit_keys(member, "delete", names, at, segment, strict=False))

    def always(self) -> None:
        """Makes every element exist for the whole scene."""
        for element in self._elements:
            element.always()

    def born_here(self, fade=0.3, wipe=None) -> None:
        """Makes every element appear in the playhead's segment, fading in over `fade` seconds
        (`None` for no fade) and wiped in as `wipe` says (the forms of `Element.wipe_in`).
        """
        if fade is not None:
            checks.non_negative("Collection.born_here()", "fade", fade)
        _wipe_form("Collection.born_here()", wipe, "wipe")
        for element in self._elements:
            element.born_here(fade, wipe)

    def reveal(self, direction="right", duration=0.3, at=None, ease=None) -> None:
        """Reveals every element, as `Element.reveal()` does, with the same arguments. It is one
        undo step."""
        for element in self._elements:
            element.reveal(direction, duration, at, ease)

    def hide(self, direction="right", duration=0.3, at=None, ease=None) -> None:
        """Hides every element, as `Element.hide()` does, with the same arguments. It is one
        undo step."""
        for element in self._elements:
            element.hide(direction, duration, at, ease)

    def stagger_births(self, start=None, order="top", cues=False, fade=None, wipe=None) -> None:
        """Makes the elements appear one per segment, from `start` (a segment number or cue name,
        the playhead's segment by default).

        `order` is `top` (top to bottom, the default), `left` or `id`. If the scene has too few
        segments, pass `cues=True` to add them. With `fade` in seconds, each element also fades in
        when it appears, as `fade_in` writes it, and with `wipe` (the forms `wipe_in` takes) it is
        also wiped in.
        """
        member = "Collection.stagger_births()"
        checks.choice(member, "order", order, ("top", "left", "id"))
        checks.boolean(member, "cues", cues)
        if fade is not None:
            checks.non_negative(member, "fade", fade)
        _wipe_form(member, wipe, "wipe")
        if not self._elements:
            return
        boxes = {e: e._box() for e in self._elements}
        keys = {
            "top": lambda e: (boxes[e][1], boxes[e][0]),
            "left": lambda e: (boxes[e][0], boxes[e][1]),
            "id": lambda e: (e._id.rstrip("0123456789"), int(e._id[len(e._id.rstrip("0123456789")):])),
        }
        if order not in keys:
            raise ValueError(f"unknown order {order!r}")
        ordered = sorted(self._elements, key=keys[order])
        first = ordered[0]
        ctx, scene = first._ctx, first._scene
        begin = (
            ctx.doc.playhead()[0]
            if start is None
            else _segment_position(ctx, scene, start, member, "start")
        )
        needed = begin + len(ordered) - len(ctx.doc.segments(scene))
        if needed > 0 and not cues:
            raise ValueError(f"{member}: {needed} more segments are needed; pass cues=True to add them")
        for _ in range(needed):
            ctx.doc.append_segment(scene)
        for offset, element in enumerate(ordered):
            element.born = begin + offset + 1
            if fade:
                element.fade_in = fade
            if wipe is not None:
                element.wipe_in = wipe

    @_labelled("Collection.group()")
    def group(self, name=None) -> Element:
        """Puts the elements into a new group and returns it."""
        checks.name("Collection.group()", "name", name)
        if not self._elements:
            raise ValueError("a group needs at least one element")
        first = self._elements[0]
        return _group(first._ctx, first._scene, self._elements, name)

    def align_to(self, x=None, y=None, to=None) -> None:
        """Aligns every element as `Element.align_to()` does, with the same arguments: inside `to`,
        the slide or each element's sized group or row. An element that is `to` itself stays.
        It is one undo step, and if one element cannot be aligned, nothing changes.
        """
        member = "Collection.align_to()"
        if x is not None:
            checks.number(member, "x", x)
        if y is not None:
            checks.number(member, "y", y)
        if x is None and y is None:
            raise checks.wrong_value(member, None, "at least one of x and y", None)
        if to is not None and not isinstance(to, (Element, Slide, Part)):
            raise checks.wrong_type(member, "to", "an element, tag, line or slide", to)
        for element in self._elements:
            if isinstance(to, Element) and to._id == element._id and to._scene == element._scene:
                continue
            element.align_to(x=x, y=y, to=to)

    def align(self, edge: str) -> None:
        """Lines the elements up by `edge`: `left`, `center` or `right` horizontally, or `top`,
        `middle` or `bottom` vertically. Writes ordinary positions.
        """
        checks.choice("Collection.align()", "edge", edge, ("left", "center", "right", "top", "middle", "bottom"))
        boxes = [e._box() for e in self._elements]
        if not boxes:
            return
        left, top, right, bottom = _union(boxes)
        for element, box in zip(self._elements, boxes):
            match edge:
                case "left":
                    offset = (left - box[0], 0)
                case "right":
                    offset = (right - box[0] - box[2], 0)
                case "center":
                    offset = ((left + right) / 2 - box[0] - box[2] / 2, 0)
                case "top":
                    offset = (0, top - box[1])
                case "bottom":
                    offset = (0, bottom - box[1] - box[3])
                case "middle":
                    offset = (0, (top + bottom) / 2 - box[1] - box[3] / 2)
                case _:
                    raise ValueError(f"unknown edge {edge!r}")
            if offset != (0, 0):
                _place_box(element, box[0] + offset[0], box[1] + offset[1])

    def center_on_slide(self, keep=False) -> None:
        """Moves the elements together to the middle of the slide, keeping their arrangement.

        `keep=True` is not available yet.
        """
        member = "Collection.center_on_slide()"
        checks.boolean(member, "keep", keep)
        if keep:
            raise ValueError(f"{member}: keep is not available yet")
        for element in self._elements:
            parent = element.parent
            if parent is not None and parent.direction is not None:
                raise ValueError(f"{member}: {element.id} is placed by {parent.id}")
        boxes = [e._box() for e in self._elements]
        if not boxes:
            return
        left, top, right, bottom = _union(boxes)
        w, h = self._elements[0]._ctx.doc.resolution()
        dx, dy = w / 2 - (left + right) / 2, h / 2 - (top + bottom) / 2
        for element, box in zip(self._elements, boxes):
            _place_box(element, box[0] + dx, box[1] + dy)

    def _distribute(self, axis: int, gap) -> None:
        items = sorted(((e._box(), e) for e in self._elements), key=lambda pair: pair[0][axis])
        if len(items) < 2:
            return
        size = axis + 2
        if gap is None:
            first, last = items[0][0], items[-1][0]
            span = last[axis] + last[size] - first[axis]
            gap = (span - sum(box[size] for box, _ in items)) / (len(items) - 1)
        cursor = items[0][0][axis]
        for box, element in items:
            target = (cursor, box[1]) if axis == 0 else (box[0], cursor)
            _place_box(element, *target)
            cursor += box[size] + gap

    def distribute_h(self, gap=None) -> None:
        """Spaces the elements evenly from left to right, keeping the outer two in place, or with a
        fixed `gap` in slide pixels.
        """
        checks.optional_number("Collection.distribute_h()", "gap", gap)
        self._distribute(0, gap)

    def distribute_v(self, gap=None) -> None:
        """Spaces the elements evenly from top to bottom, keeping the outer two in place, or with a
        fixed `gap` in slide pixels.
        """
        checks.optional_number("Collection.distribute_v()", "gap", gap)
        self._distribute(1, gap)

    def arrange_grid(self, cols: int, gap=0, at=None) -> None:
        """Arranges the elements in a grid of `cols` columns, in reading order, with `gap` pixels
        between cells, starting at `at` (the current top left by default). Writes ordinary positions.
        """
        member = "Collection.arrange_grid()"
        checks.integer(member, "cols", cols)
        if cols < 1:
            raise checks.wrong_value(member, "cols", "1 or more", cols)
        checks.number(member, "gap", gap)
        if at is not None:
            checks.point(member, "at", at)
        _arrange(self._elements, cols, 1, (gap, gap), at, None, "rows", "position", member)

    def __len__(self) -> int:
        functions.guard()
        return len(self._elements)

    def __iter__(self):
        functions.guard()
        return iter(self._elements)

    def __getitem__(self, index):
        functions.guard()
        if isinstance(index, slice):
            return Collection(self._elements[index], self._ctx)
        return self._elements[checks.index("elements[]", "index", index, len(self._elements))]

    def __repr__(self) -> str:
        count = len(self._elements)
        shown = ", ".join(e.id for e in self._elements[:8])
        more = ", …" if count > 8 else ""
        return f"<{count} element{'' if count == 1 else 's'}: {shown}{more}>"


def _siblings(ctx: Context, scene: str, parent: str | None) -> list[str]:
    """The IDs of the children of `parent`, or of the scene's top level, in order."""
    return ctx.doc.element_ids(scene) if parent is None else ctx.doc.children(scene, parent)


def _one_scene(member: str, elements: list) -> str:
    scenes = {e._scene for e in elements}
    if len(scenes) != 1:
        raise ValueError(f"{member}: the elements must all be in one scene")
    return scenes.pop()


def _made(ctx: Context, scene: str, ids: list[str], report: str) -> list[Element]:
    """Records, selects and reports the copies just inserted into `scene`."""
    copies = [Element(ctx, scene, copy_id) for copy_id in ids]
    for copy in copies:
        ctx.created.add((scene, copy._id))
        ctx.counts["created"] += 1
    if scene == ctx.doc.current_scene():
        ctx.selection = [(scene, copy._id) for copy in copies]
    if report:
        print(report)
    return copies


def _duplicate(ctx: Context, elements: list[Element], drawings: str) -> list[Element]:
    """Copies elements in place. One snapshot of the whole set, so expressions among the elements
    follow their copies."""
    if not elements:
        return []
    scene = _one_scene("duplicate()", elements)
    clip = ctx.doc.copy_snapshot(scene, [e._id for e in elements])
    ids, report = ctx.doc.instantiate_into(scene, clip, None, None, drawings, False, True)
    return _made(ctx, scene, ids, report)


def _copy_to_clipboard(ctx: Context, elements: list[Element]) -> None:
    scene = _one_scene("copy()", elements) if elements else ctx.doc.current_scene()
    ctx.doc.set_clipboard(ctx.doc.copy_snapshot(scene, [e._id for e in elements]))


def _cut(ctx: Context, elements: list[Element]) -> None:
    scene = _one_scene("cut()", elements) if elements else ctx.doc.current_scene()
    clip = ctx.doc.copy_snapshot(scene, [e._id for e in elements])
    for root in json.loads(clip)["roots"]:
        Element(ctx, scene, root["element"]["id"]).delete()
    ctx.doc.set_clipboard(clip)


def _copy_to(ctx: Context, elements: list[Element], scene, parent, drawings, member: str):
    if not isinstance(scene, SceneRef):
        raise checks.wrong_type(member, "scene", "a scene, such as project.scenes[\"intro\"]", scene)
    checks.drawings(member, "drawings", drawings)
    if parent is not None:
        checks.element_of(member, "parent", parent, Element)
        if parent._scene != scene._id or parent.kind != "group":
            raise ValueError(f'{member}: parent must be a group in scene "{scene.name}"')
    if not elements:
        return []
    source = _one_scene(member, elements)
    clip = ctx.doc.copy_snapshot(source, [e._id for e in elements])
    parent_id = None if parent is None else parent._id
    ids, report = ctx.doc.instantiate_into(scene._id, clip, parent_id, None, drawings, True)
    return _made(ctx, scene._id, ids, report)


def _reordered(order: list[str], chosen: set[str], step: str) -> list[str]:
    """`order` after moving `chosen` as a block: one place, or to an end. Those already at the
    edge stay, without blocking the rest."""
    result = list(order)
    if step == "forward":
        for i in range(len(result) - 2, -1, -1):
            if result[i] in chosen and result[i + 1] not in chosen:
                result[i], result[i + 1] = result[i + 1], result[i]
    elif step == "backward":
        for i in range(1, len(result)):
            if result[i] in chosen and result[i - 1] not in chosen:
                result[i], result[i - 1] = result[i - 1], result[i]
    elif step == "front":
        result = [x for x in order if x not in chosen] + [x for x in order if x in chosen]
    else:
        result = [x for x in order if x in chosen] + [x for x in order if x not in chosen]
    return result


def _reorder(ctx: Context, elements: list[Element], step: str) -> None:
    """Moves elements within their own parents; nothing moves if nothing would change."""
    groups: dict[tuple[str, str | None], set[str]] = {}
    for element in elements:
        parent, _ = ctx.doc.locate(element._scene, element._id)
        groups.setdefault((element._scene, parent), set()).add(element._id)
    for (scene, parent), chosen in groups.items():
        current = _siblings(ctx, scene, parent)
        wanted = _reordered(current, chosen, step)
        for position, wanted_id in enumerate(wanted):
            if current[position] == wanted_id:
                continue
            ctx.doc.reparent(scene, wanted_id, parent, position)
            current.remove(wanted_id)
            current.insert(position, wanted_id)
            if wanted_id in chosen:
                ctx.touch(scene, wanted_id, "moved")


def _paste_function(ctx: Context):
    def paste(drawings="copy") -> Collection:
        """Pastes the editor clipboard (from `copy()`, `cut()` or Ctrl+C) into the current scene
        and returns the copies, which are selected. They go at the end of the selected group, or
        after the last selected element, or at the end of the scene when nothing is selected, at the
        same positions as the originals. See `Element.duplicate()` for `drawings`.
        """
        checks.drawings("paste()", "drawings", drawings)
        clip = ctx.doc.clipboard()
        if clip is None:
            raise ValueError("paste(): the clipboard is empty")
        scene = ctx.doc.current_scene()
        chosen = ctx.selection if ctx.selection is not None else [(scene, i) for i in ctx.doc.selection()]
        selected = [element for owner, element in chosen if owner == scene]
        parent = index = None
        if len(selected) == 1 and Element(ctx, scene, selected[0]).kind == "group":
            parent = selected[0]
        elif selected:
            order = ctx.doc.all_element_ids(scene)
            last = max(selected, key=order.index)
            parent, at = ctx.doc.locate(scene, last)
            index = at + 1
        ids, report = ctx.doc.instantiate_into(scene, clip, parent, index, drawings, True)
        return Collection(_made(ctx, scene, ids, report), ctx)

    return paste


# Names this module uses only while its code runs, from modules that also need it: the
# package gives them to it once every module is loaded (see `__init__.py`).
_LATE = {
    "element": ('Element',),
    "project": ('Slide',),
    "scene": ('SceneRef',),
    "timeline": ('_EASES', '_segment_position',),
}
