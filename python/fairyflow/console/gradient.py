"""Linear gradient fills (feature 033): `gradient(*stops, angle=0)` and the `Gradient` value.

A gradient is plain data. It is accepted wherever a fill is, and `repr()` gives the form the
console echoes, so what is printed runs and gives back the same gradient.
"""

from __future__ import annotations

from fairyflow.console import checks

_MEMBER = "gradient()"


def _number(value) -> float | int:
    """Whole numbers plainly; positions and angles keep up to four decimals, as files do."""
    rounded = round(float(value), 4)
    return int(rounded) if rounded.is_integer() else rounded


def _text(value) -> str:
    """A number as the echo writes it: the shortest text, no trailing zeros."""
    return repr(_number(value))


def _quoted(color: str) -> str:
    escaped = color.replace("\\", "\\\\").replace('"', '\\"')
    return f'"{escaped}"'


def _is_number(value) -> bool:
    return checks.is_number(value)


def _check_color(index: int, value) -> str:
    try:
        return checks.color(_MEMBER, None, value)
    except (TypeError, ValueError):
        raise ValueError(f"{_MEMBER}: stop {index} color: not a color or constant: {value!r}") from None


def _evenly_spaced(positions) -> bool:
    n = len(positions)
    if n == 1:
        return positions[0] == 0
    return all(abs(p - i / (n - 1)) <= 0.5e-4 for i, p in enumerate(positions))


class Gradient:
    """A linear gradient fill: `.stops` is a tuple of `(position, color)` from 0 to 1, and
    `.angle` is in degrees (0 runs from bottom to top, angles turn clockwise, as in CSS). Make
    one with `gradient()`."""

    __slots__ = ("_stops", "_angle")

    def __init__(self, stops, angle: float = 0):
        object.__setattr__(self, "_stops", tuple((_number(p), c) for p, c in stops))
        object.__setattr__(self, "_angle", _number(angle))

    def __setattr__(self, name, value):
        raise AttributeError("a Gradient cannot be changed; make a new one with gradient()")

    @property
    def stops(self) -> tuple[tuple[float, str], ...]:
        """The stops as `(position, color)` pairs, positions from 0 to 1, in order."""
        return self._stops

    @property
    def angle(self) -> float:
        """The direction in degrees: 0 runs from bottom to top, and angles turn clockwise, as in CSS."""
        return self._angle

    def _key(self):
        """What the gradient is, whatever spelling its colors were given in: `"red"` and
        `"#ff0000ff"` are one color."""
        from fairyflow._native import stored_color

        return tuple((p, stored_color(c)) for p, c in self._stops), self._angle

    def __eq__(self, other) -> bool:
        return isinstance(other, Gradient) and self._key() == other._key()

    def __hash__(self) -> int:
        return hash(self._key())

    def __repr__(self) -> str:
        if _evenly_spaced([p for p, _ in self._stops]):
            parts = [_quoted(c) for _, c in self._stops]
        else:
            parts = [f"({_text(p)}, {_quoted(c)})" for p, c in self._stops]
        if self._angle != 0:
            parts.append(f"angle={_text(self._angle)}")
        return f"gradient({', '.join(parts)})"

    def to_json(self) -> dict:
        """The form scene files and keys write: `{"linear": {"angle": …, "stops": [[pos, color], …]}}`."""
        return {"linear": {"angle": self._angle, "stops": [[p, c] for p, c in self._stops]}}

    @classmethod
    def from_json(cls, value: dict) -> Gradient:
        """The value of the form `to_json()` writes, as the document gives it back."""
        linear = value["linear"]
        return cls([(p, c) for p, c in linear["stops"]], linear.get("angle", 0))


def gradient(*stops, angle=0) -> Gradient:
    """A linear gradient fill, for `fill=` of rectangles, ellipses and paths, their `fill`
    member, `key(fill=…)` and a style's `fill`.

    Give the stops as colors, spread evenly from 0 to 1, or as `(position, color)` pairs with
    positions from 0 to 1 that never decrease; two stops at one position make a sharp edge.
    `angle` is in degrees: 0 runs from bottom to top, 90 from left to right, and angles turn
    clockwise, as in CSS. A stop may name a color constant, and then follows it.

        gradient("tomato", "gold", angle=90)
        gradient((0, "black"), (0.3, "black"), (0.3, "white"), (1, "white"))

    The result is a `Gradient`: `.stops` holds `(position, color)` pairs and `.angle` the
    degrees. Reading a gradient fill gives one back, and it prints as the call that makes it.
    """
    if not _is_number(angle):
        raise TypeError(f"{_MEMBER}: angle: expected a number, got {angle!r}")
    if angle != angle or angle in (float("inf"), float("-inf")):
        raise ValueError(f"{_MEMBER}: angle: expected a finite number, got {angle!r}")
    if not stops:
        raise ValueError(f"{_MEMBER}: needs at least one stop")
    pairs = [isinstance(s, (tuple, list)) for s in stops]
    if any(pairs) and not all(pairs):
        raise TypeError(f"{_MEMBER}: give all stops as colors or all as (position, color) pairs")
    if all(pairs):
        checked = []
        for index, stop in enumerate(stops, 1):
            if len(stop) != 2 or not _is_number(stop[0]) or not isinstance(stop[1], str):
                raise TypeError(f"{_MEMBER}: stop {index}: pairs are (position, color), got {tuple(stop)!r}")
            position, color = stop
            if not 0 <= position <= 1:
                raise ValueError(
                    f"{_MEMBER}: stop {index} position must be from 0 to 1, got {_number(position)!r}"
                )
            checked.append((position, _check_color(index, color)))
        for before, after in zip(checked, checked[1:]):
            if after[0] < before[0]:
                raise ValueError(
                    f"{_MEMBER}: stop positions must not decrease "
                    f"({_number(after[0])!r} after {_number(before[0])!r})"
                )
    else:
        colors = [_check_color(index, c) for index, c in enumerate(stops, 1)]
        n = len(colors)
        checked = [(0 if n == 1 else i / (n - 1), c) for i, c in enumerate(colors)]
    return Gradient(checked, angle)
