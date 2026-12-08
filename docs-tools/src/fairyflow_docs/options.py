"""Options of ``fairyflow`` and ``fairyflow-shot`` fences (contracts/fences.md)."""

from __future__ import annotations

import json
import re
import shlex
from dataclasses import asdict, dataclass, field, replace

REGIONS = ("canvas", "console", "timeline", "tree", "properties", "strip", "scenes")
GUI_MARKER = "--- gui"
# ARIA roles a step may name an element by, as `button "Add stop"`.
ROLES = ("button", "checkbox", "combobox", "link", "menuitem", "option", "slider", "tab", "textbox")
ACTIONS = ("click", "hover", "select", "fill", "press", "mark", "shot")
HIGHLIGHT = ("hl_lines", "linenums", "title")
COMMON = {"width", "prologue", "position", *HIGHLIGHT}
ALLOWED = {
    "slide": COMMON | {"show", "animate", "video"},
    "shot": COMMON | {"typed", "crop", "show_code"},
}
SHOT_ONLY = {"typed", "crop", "show_code"}
DEFAULT_WIDTH = {"slide": 960, "shot": 1920}
_AT = re.compile(r"^(\d+)@(\d+(?:\.\d+)?)$")
_RANGE = re.compile(r"^(\d+)(?:-(\d+))?$")


class OptionError(ValueError):
    """A fence option that is unknown or has a bad value."""


@dataclass(frozen=True)
class Moment:
    """A point to picture: `final`, `cues`, a cue by number or name, or a time in a segment."""

    kind: str  # "final" | "cues" | "cue" | "at"
    segment: int | None = None  # 1-based
    name: str | None = None
    seconds: float | None = None


@dataclass(frozen=True)
class ExampleOptions:
    kind: str  # "slide" | "shot"
    show: tuple[Moment, ...] = (Moment("final"),)
    animate: tuple[int, int] | str | None = None  # (first, last) 1-based, or "all"
    video: bool = False
    width: int = 960
    prologue: str | None = None
    typed: str | None = None
    crop: str | None = None
    show_code: bool = True
    position: str = "bottom"
    steps: tuple[dict, ...] = ()  # GUI steps after `--- gui`, see parse_steps
    highlight: dict = field(default_factory=dict)

    def normalized(self) -> str:
        """A stable text form of everything that affects the result, for the cache key."""
        data = asdict(self)
        data.pop("highlight")
        data.pop("position")
        data.pop("show_code")
        return json.dumps(data, sort_keys=True)


def parse_moments(text: str) -> tuple[Moment, ...]:
    moments = []
    for part in (p.strip() for p in text.split(",")):
        if not part:
            raise OptionError(f"empty moment in show={text!r}")
        if part in ("final", "cues"):
            moments.append(Moment(part))
        elif part.isdigit():
            if int(part) < 1:
                raise OptionError("cues are numbered from 1")
            moments.append(Moment("cue", segment=int(part)))
        elif m := _AT.match(part):
            if int(m.group(1)) < 1:
                raise OptionError("segments are numbered from 1")
            moments.append(Moment("at", segment=int(m.group(1)), seconds=float(m.group(2))))
        elif re.fullmatch(r"[A-Za-z_][\w-]*", part):
            moments.append(Moment("cue", name=part))
        else:
            raise OptionError(f"bad moment {part!r}: use final, cues, a cue number or name, or N@seconds")
    return tuple(moments)


def _flag(name: str, value: str) -> bool:
    if value in (name, "true", "yes", "1"):
        return True
    if value in ("false", "no", "0"):
        return False
    raise OptionError(f"{name} must be true or false, not {value!r}")


def parse_options(kind: str, raw: dict[str, str]) -> ExampleOptions:
    """Parses and validates the options of one fence. `kind` is "slide" or "shot"."""
    unknown = sorted(set(raw) - ALLOWED[kind])
    if unknown:
        misplaced = [k for k in unknown if k in SHOT_ONLY]
        if misplaced:
            raise OptionError(f"{', '.join(misplaced)} only works on fairyflow-shot blocks")
        raise OptionError(f"unknown option {', '.join(unknown)}")
    modes = [k for k in ("show", "animate", "video") if k in raw]
    if len(modes) > 1:
        raise OptionError(f"{' and '.join(modes)} cannot be combined")

    values: dict = {"kind": kind, "width": DEFAULT_WIDTH[kind]}
    if "show" in raw:
        values["show"] = parse_moments(raw["show"])
    if "animate" in raw:
        text = raw["animate"]
        if text in ("animate", "all"):
            values["animate"] = "all"
        elif m := _RANGE.match(text):
            first = int(m.group(1))
            last = int(m.group(2) or first)
            if first < 1 or last < first:
                raise OptionError(f"bad segment range animate={text!r}")
            values["animate"] = (first, last)
        else:
            raise OptionError(f"animate takes a segment range like 2-3, not {text!r}")
    if "video" in raw:
        values["video"] = _flag("video", raw["video"])
    if "width" in raw:
        if not raw["width"].isdigit() or not 16 <= int(raw["width"]) <= 3840:
            raise OptionError(f"width must be a number of pixels from 16 to 3840, not {raw['width']!r}")
        values["width"] = int(raw["width"])
    if "prologue" in raw:
        if "/" in raw["prologue"] or not raw["prologue"].endswith(".py"):
            raise OptionError("prologue names a .py file in docs/assets/samples/")
        values["prologue"] = raw["prologue"]
    if "position" in raw:
        if raw["position"] not in ("top", "bottom"):
            raise OptionError("position is top or bottom")
        values["position"] = raw["position"]
    if "typed" in raw:
        values["typed"] = raw["typed"]
    if "crop" in raw:
        crops = (*REGIONS, "auto")
        if raw["crop"] not in crops:
            raise OptionError(f"crop is one of {', '.join(crops)}, not {raw['crop']!r}")
        values["crop"] = raw["crop"]
    if "show_code" in raw:
        values["show_code"] = _flag("show_code", raw["show_code"])
    values["highlight"] = {k: raw[k] for k in HIGHLIGHT if k in raw}
    return ExampleOptions(**values)


def split_steps(source: str) -> tuple[str, str | None]:
    """Splits a block into its code and the GUI steps after a `--- gui` line, if any."""
    lines = source.split("\n")
    for index, line in enumerate(lines):
        if line.strip() == GUI_MARKER:
            return "\n".join(lines[:index]).rstrip(), "\n".join(lines[index + 1:])
    return source, None


def _target(tokens: list[str], line: str) -> dict:
    """Takes an element's description off the front of `tokens`."""
    if not tokens:
        raise OptionError(f"step {line!r} names no element")
    first = tokens.pop(0)
    for prefix in ("testid", "region"):
        if first.startswith(prefix + ":"):
            name = first[len(prefix) + 1:]
            if prefix == "region" and name not in REGIONS:
                raise OptionError(f"region is one of {', '.join(REGIONS)}, not {name!r}")
            return {"by": prefix, "name": name}
    if first in (*ROLES, "text", "label"):
        if not tokens:
            raise OptionError(f'step {line!r}: {first} needs a quoted name, as {first} "Add stop"')
        return {"by": "role" if first in ROLES else first, "role": first, "name": tokens.pop(0)}
    raise OptionError(
        f"step {line!r}: an element is testid:NAME, region:AREA, text \"…\", label \"…\""
        f" or a role ({', '.join(ROLES)}) with a quoted name"
    )


def parse_step(line: str) -> dict:
    try:
        tokens = shlex.split(line)
    except ValueError as error:
        raise OptionError(f"step {line!r}: {error}") from None
    action = tokens.pop(0)
    if action not in ACTIONS:
        raise OptionError(f"step {line!r}: the action is one of {', '.join(ACTIONS)}")
    step: dict = {"action": action, "line": line}
    if action == "press":
        if len(tokens) != 1:
            raise OptionError(f"step {line!r}: press takes one key, as press Enter")
        step["key"] = tokens.pop()
    elif action == "shot":
        if len(tokens) > 1:
            raise OptionError(f'step {line!r}: shot takes at most a caption, as shot "Pick a color"')
        step["caption"] = tokens.pop() if tokens else ""
    else:
        step["target"] = _target(tokens, line)
        if action in ("select", "fill"):
            if len(tokens) != 1:
                raise OptionError(f"step {line!r}: {action} takes an element and one value")
            step["value"] = tokens.pop()
        elif action == "mark":
            if tokens and tokens[0].isdigit():
                step["number"] = int(tokens.pop(0))
            if tokens:
                step["label"] = tokens.pop(0)
    if tokens:
        raise OptionError(f"step {line!r}: unexpected {' '.join(tokens)!r}")
    return step


def parse_steps(text: str) -> tuple[dict, ...]:
    """One step per line; blank lines and `#` comments are skipped.

    click/hover ELEMENT · select ELEMENT VALUE · fill ELEMENT TEXT · press KEY ·
    mark ELEMENT [NUMBER] ["label"] · shot ["caption"]
    """
    return tuple(parse_step(line) for line in (raw.strip() for raw in text.splitlines())
                 if line and not line.startswith("#"))


def parse_example(kind: str, source: str, raw: dict[str, str]) -> tuple[str, ExampleOptions]:
    """The code to run and the options of a block, its GUI steps included."""
    code, steps_text = split_steps(source)
    options = parse_options(kind, raw)
    if steps_text is not None:
        if kind != "shot":
            raise OptionError(f"{GUI_MARKER} steps only work on fairyflow-shot blocks")
        options = replace(options, steps=parse_steps(steps_text))
    if options.crop == "auto" and not any(s["action"] == "mark" for s in options.steps):
        raise OptionError('crop="auto" crops to the marks, so it needs a mark step')
    return code, options
