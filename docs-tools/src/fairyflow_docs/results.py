"""Turns stored example results into HTML for the pages (contracts/fences.md)."""

from __future__ import annotations

import html
import json
import os

from fairyflow_docs import cache


def _url(key: str, file: str) -> str:
    base = os.environ.get("FAIRYFLOW_DOCS_BASE_URL", "").rstrip("/")
    return f"{base}/assets/generated/{key}/{file}"


def error_html(message: str) -> str:
    return (
        '<div class="fairyflow-error"><strong>Example failed:</strong>'
        f"<pre>{html.escape(message)}</pre></div>"
    )


def _figure(key: str, file: str, label: str, width: int, height: int) -> str:
    caption = f"<figcaption>{html.escape(label)}</figcaption>" if label else ""
    alt = html.escape(label or "Rendered slide")
    return (
        f'<figure><img src="{_url(key, file)}" width="{width}" height="{height}" '
        f'alt="{alt}" loading="lazy">{caption}</figure>'
    )


def stills_html(result: dict) -> str:
    key, width, height = result["key"], result["width"], result["height"]
    figures = "".join(_figure(key, s["file"], s["label"], width, height) for s in result["stills"])
    return f'<div class="fairyflow-stills">{figures}</div>'


def player_html(result: dict) -> str:
    data = {
        "base": _url(result["key"], ""),
        "fps": result["player"]["fps"],
        "segments": result["player"]["segments"],
        "width": result["width"],
        "height": result["height"],
    }
    return (
        f'<div class="fairyflow-player" data-player="{html.escape(json.dumps(data))}">'
        f"{stills_html(result)}</div>"
    )


def _shot_alt(caption: str, marks: list) -> str:
    """Says what the callouts on an editor screenshot point at, for readers who cannot see it."""
    parts = [caption or "Editor screenshot"]
    for mark in marks:
        if mark["label"]:
            parts.append(f"{mark['number']}: {mark['label']}" if mark["number"] is not None else mark["label"])
    return ". ".join(parts)


def shot_html(result: dict) -> str:
    """One editor screenshot, or a numbered row of them when the GUI steps took several."""
    shots = result["shots"]
    figures = []
    for number, shot in enumerate(shots, 1):
        caption = shot["caption"]
        if len(shots) > 1:
            caption = f"{number}. {caption}" if caption else f"{number}."
        figures.append(
            f'<figure class="fairyflow-shot"><img src="{_url(result["key"], shot["file"])}" '
            f'width="{shot["width"]}" height="{shot["height"]}" '
            f'alt="{html.escape(_shot_alt(caption, shot.get("marks", [])))}" loading="lazy">'
            + (f"<figcaption>{html.escape(caption)}</figcaption>" if caption else "")
            + "</figure>"
        )
    if len(figures) == 1:
        return figures[0]
    return f'<div class="fairyflow-shots">{"".join(figures)}</div>'


def video_html(result: dict) -> str:
    return (
        f'<video controls preload="metadata" width="{result["width"]}">'
        f'<source src="{_url(result["key"], result["video"])}" type="video/mp4"></video>'
    )


def result_html(result: dict) -> str:
    kind = result["kind"]
    if kind == "shot":
        return shot_html(result)
    if kind == "video":
        return video_html(result)
    if kind == "player":
        return player_html(result)
    return stills_html(result)


def output_html(kind: str, source: str, parsed) -> str:
    """The pictures for an example, its recorded failure, or (under serve) a fresh run."""
    from fairyflow_docs import examples
    from fairyflow_docs.runner import ExampleFailure

    try:
        key = examples.key_for(kind, source, parsed)
    except RuntimeError as error:
        return error_html(str(error))
    result = cache.load_result(key)
    if result is not None:
        return result_html(result)
    failure = cache.load_failure(key)
    if failure is not None:
        return error_html(f"{failure['stage']}: {failure['message']}")
    if os.environ.get("FAIRYFLOW_DOCS_INLINE") == "1":
        try:
            return result_html(examples.run(kind, source, parsed, key))
        except ExampleFailure as failure:
            cache.store_failure(key, {"location": "", "stage": failure.stage, "message": failure.message})
            return error_html(f"{failure.stage}: {failure.message}")
    return error_html("this example was not prepared; build the site with `uv run fairyflow-docs build`")
