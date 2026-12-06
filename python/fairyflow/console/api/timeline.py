"""Segments and the playhead."""

from __future__ import annotations

import typing

from .. import checks

from ._common import _labelled, _number
from ._fields import _MEMBERS

if typing.TYPE_CHECKING:  # what `_LATE` hands over at run time, and names only annotations use
    from ._common import Context


_EASES = ("linear", "ease-in", "ease-out", "ease-in-out", "step", "ease_in", "ease_out", "ease_in_out")


_KEYABLE = {name for name, member in _MEMBERS.items() if member["keyable"]} | {"scale", "align", "clip"}


def _segment_position(ctx: Context, scene: str, value, member="segment", argument=None) -> int:
    """The 0-based position of a segment given as a 1-based number or a cue name."""
    segments = ctx.doc.segments(scene)
    if isinstance(value, str):
        for index, (cue, _) in enumerate(segments):
            if cue == value:
                return index
        raise checks.wrong_value(member, argument, "a segment number or the name of a cue", value)
    if not isinstance(value, int) or isinstance(value, bool):
        raise checks.wrong_type(member, argument, "a segment number from 1 or a cue name", value)
    if not 1 <= value <= len(segments):
        raise checks.wrong_value(member, argument, f"between 1 and {len(segments)}", value)
    return value - 1


class Segment:
    """A span of the timeline between two cues, or between a cue and the scene's start or end."""
    __slots__ = ("_ctx", "_scene", "_index")

    def __init__(self, ctx: Context, scene: str, index: int):
        self._ctx = ctx
        self._scene = scene
        self._index = index

    @property
    def number(self) -> int:
        """The segment's position, from 1."""
        return self._index + 1

    @property
    def cue(self) -> str | None:
        """The name of the cue that ends this segment, or `None`. Set it to name or rename the cue."""
        return self._ctx.doc.segments(self._scene)[self._index][0]

    @cue.setter
    @_labelled(lambda self: f"segments[{self._index}].cue")
    def cue(self, name: str | None):
        checks.optional_text(f"segments[{self._index}].cue", None, name)
        self._ctx.doc.rename_cue(self._scene, self._index, name)
        self._ctx.counts["renamed cue"] += 1

    @property
    def duration(self):
        """How long the segment lasts, in seconds; 0 on a static segment. Set it to retime the segment: every keyframe in it, of every element, moves in proportion, so its animations get slower or faster and keep their shape. An empty segment just gets that length. Other segments keep their timing. To add a hold without slowing anything, use `scene.insert_time()` at the segment's end."""
        return _number(self._ctx.doc.segments(self._scene)[self._index][1] / 1000)

    @duration.setter
    @_labelled(lambda self: f"segments[{self._index}].duration")
    def duration(self, seconds: float):
        checks.non_negative(f"segments[{self._index}].duration", None, seconds)
        if self._ctx.doc.set_duration(self._scene, self._index, seconds * 1000):
            self._ctx.counts["changed duration"] += 1

    def delete_cue(self) -> None:
        """Removes the cue that ends this segment, joining it with the next one."""
        self._ctx.doc.delete_cue(self._scene, self._index)
        self._ctx.counts["deleted cue"] += 1

    def __repr__(self) -> str:
        cue = self.cue
        return f"<segment {self.number}{'' if cue is None else ' ' + cue}>"


class Segments:
    """The segments of a scene. Index by number from 0 like a list, or by cue name:
    `scene.segments["reveal"]`.
    """
    __slots__ = ("_ctx", "_scene")

    def __init__(self, ctx: Context, scene: str):
        self._ctx = ctx
        self._scene = scene

    def _count(self) -> int:
        return len(self._ctx.doc.segments(self._scene))

    def __len__(self) -> int:
        return self._count()

    def __iter__(self):
        return (Segment(self._ctx, self._scene, i) for i in range(self._count()))

    def __getitem__(self, key):
        if isinstance(key, str):
            position = _segment_position(self._ctx, self._scene, key, "segments[]", "key")
            return Segment(self._ctx, self._scene, position)
        index = checks.index("segments[]", "key", key, self._count())
        return Segment(self._ctx, self._scene, index)

    def __repr__(self) -> str:
        return repr(list(self))


class Playhead:
    """Where in the current scene's timeline commands act."""

    __slots__ = ("_ctx",)

    def __init__(self, ctx: Context):
        self._ctx = ctx

    @property
    def segment(self) -> int:
        """The playhead's segment, from 1. Setting it keeps the time."""
        return self._ctx.doc.playhead()[0] + 1

    @segment.setter
    def segment(self, value):
        index = _segment_position(self._ctx, self._ctx.doc.current_scene(), value, "playhead.segment")
        self._ctx.doc.set_playhead(index, self.time * 1000)

    @property
    def time(self):
        """The playhead's time within its segment, in seconds."""
        return _number(self._ctx.doc.playhead()[1] / 1000)

    @time.setter
    @_labelled("playhead.time")
    def time(self, value):
        checks.non_negative("playhead.time", None, value)
        self.go(self.segment, value)

    def go(self, segment, time=0) -> None:
        """Moves the playhead to `segment` (a number from 1 or a cue name), `time` seconds in."""
        index = _segment_position(
            self._ctx, self._ctx.doc.current_scene(), segment, "playhead.go()", "segment"
        )
        checks.non_negative("playhead.go()", "time", time)
        try:
            self._ctx.doc.set_playhead(index, time * 1000)
        except ValueError as error:
            raise checks.wrong_value("playhead.go()", "time", "within the segment", time) from error

    def __repr__(self) -> str:
        return f"<playhead at segment {self.segment}, {self.time} s>"


_LATE: dict[str, tuple[str, ...]] = {}
