"""Turns an example's moments into pictures with the editor's renderer."""

from __future__ import annotations

from dataclasses import dataclass

from fairyflow_docs import cache
from fairyflow_docs.options import ExampleOptions
from fairyflow_docs.runner import ExampleFailure, Session

FPS = 24


@dataclass(frozen=True)
class Shot:
    label: str
    segment: int  # 0-based
    ms: float | None  # None is the segment's end
    file: str


def _cue_label(index: int, segments: list) -> str:
    name = segments[index].get("cue")
    return f"Cue {index + 1}" + (f" · {name}" if name else "")


def plan_moments(options: ExampleOptions, segments: list) -> list[Shot]:
    """The stills an example asks for, given the scene's segments after its commands."""
    count = len(segments)
    shots: list[Shot] = []
    for moment in options.show:
        if moment.kind == "final":
            label = "Final" if len(options.show) > 1 else ""
            shots.append(Shot(label, count - 1, None, "final.png"))
        elif moment.kind == "cues":
            shots.extend(Shot(_cue_label(i, segments), i, None, f"cue{i + 1}.png") for i in range(count))
        elif moment.kind == "cue":
            if moment.name is not None:
                found = [i for i, s in enumerate(segments) if s.get("cue") == moment.name]
                if not found:
                    raise ExampleFailure("moment", f"no cue called {moment.name}")
                index = found[0]
            else:
                index = moment.segment - 1
                if index >= count:
                    raise ExampleFailure("moment", f"the scene has cues 1 to {count}, not {moment.segment}")
            shots.append(Shot(_cue_label(index, segments), index, None, f"cue{index + 1}.png"))
        else:  # "at"
            index = moment.segment - 1
            if index >= count:
                raise ExampleFailure("moment", f"the scene has segments 1 to {count}, not {moment.segment}")
            duration = segments[index]["duration_ms"] / 1000
            if moment.seconds > duration:
                raise ExampleFailure(
                    "moment", f"segment {moment.segment} lasts {duration:g} s, not {moment.seconds:g} s"
                )
            name = f"s{index + 1}_at{moment.seconds:g}.png".replace(".", "_", 1)
            shots.append(Shot(f"Segment {index + 1}, {moment.seconds:g} s", index, moment.seconds * 1000, name))
    unique: dict[str, Shot] = {}
    for shot in shots:
        unique.setdefault(shot.file, shot)
    return list(unique.values())


def _segment_range(options: ExampleOptions, count: int) -> range:
    if options.animate in (None, "all"):
        return range(count)
    first, last = options.animate
    if last > count:
        raise ExampleFailure("moment", f"the scene has segments 1 to {count}, not {last}")
    return range(first - 1, last)


def render_slide(session: Session, options: ExampleOptions, key: str) -> dict:
    """Stops the editor, then renders the saved project. Returns the stored result."""
    from fairyflow._native import render_moments

    segments = session.segments
    animated = options.animate is not None or options.video
    if animated:
        stills = [Shot(_cue_label(i, segments), i, None, f"cue{i + 1}.png")
                  for i in _segment_range(options, len(segments))]
    else:
        stills = plan_moments(options, segments)
    frames: list[tuple[int, list[Shot]]] = []
    if animated:
        for index in _segment_range(options, len(segments)):
            duration = segments[index]["duration_ms"]
            count = int(duration * FPS / 1000)
            times = [i * 1000 / FPS for i in range(count + 1)]
            if not times or times[-1] < duration:
                times.append(None)
            frames.append(
                (index, [Shot("", index, t, f"s{index + 1}_{n:04d}.png") for n, t in enumerate(times)])
            )
    session.stop()
    every = stills + [shot for _, shots in frames for shot in shots]
    try:
        pictures = render_moments(
            session.project, session.scene, [(s.segment, s.ms) for s in every], options.width
        )
    except (LookupError, ValueError, RuntimeError) as error:
        raise ExampleFailure("render", str(error)) from error
    folder = cache.new_result_dir(key)
    for shot, png in zip(every, pictures, strict=True):
        (folder / shot.file).write_bytes(png)
    height = round(options.width * 1080 / 1920)
    result: dict = {
        "key": key,
        "kind": "player" if animated else "stills",
        "width": options.width,
        "height": height,
        "stills": [{"label": s.label, "file": s.file} for s in stills],
    }
    if animated:
        result["player"] = {
            "fps": FPS,
            "segments": [
                {"label": _cue_label(index, segments), "frames": [s.file for s in shots]}
                for index, shots in frames
            ],
        }
    return result
