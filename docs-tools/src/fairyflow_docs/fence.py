"""pymdownx.superfences handlers for ``fairyflow`` and ``fairyflow-shot`` blocks."""

from __future__ import annotations

from fairyflow_docs.options import OptionError, parse_options
from fairyflow_docs.pages import normalize_source
from fairyflow_docs.results import error_html


def fairyflow_validator(language: str, inputs: dict, options: dict, attrs: dict, md) -> bool:
    """Accepts every option, so a bad one is reported on the page instead of
    silently turning the block into plain text. `attrs` must stay empty."""
    options["fairyflow_raw"] = dict(inputs)
    return True


def _highlight(source: str, highlight: dict, md, **kwargs) -> str:
    return md.preprocessors["fenced_code_block"].highlight(
        src=source, language="python", options=dict(highlight), md=md, **kwargs
    )


def _arrange(code: str, output: str, position: str) -> str:
    parts = [output, code] if position == "top" else [code, output]
    return '<div class="fairyflow-example">' + "\n".join(p for p in parts if p) + "</div>"


def _format(kind: str, source: str, options: dict, md, **kwargs) -> str:
    raw = options.pop("fairyflow_raw", {})
    try:
        parsed = parse_options(kind, raw)
    except OptionError as error:
        return _arrange(_highlight(source, {}, md, **kwargs), error_html(f"options: {error}"), "bottom")
    code = _highlight(source, parsed.highlight, md, **kwargs)
    if kind == "shot" and not parsed.show_code:
        code = ""
    output = _output(kind, normalize_source(source), parsed)
    return _arrange(code, output, parsed.position)


def _output(kind: str, source: str, parsed) -> str:
    """The pictures for an example, or an error box."""
    from fairyflow_docs import results

    return results.output_html(kind, source, parsed)


def fairyflow_fence(source: str, language: str, class_name: str, options: dict, md, **kwargs) -> str:
    return _format("slide", source, options, md, **kwargs)


def fairyflow_shot_fence(source: str, language: str, class_name: str, options: dict, md, **kwargs) -> str:
    return _format("shot", source, options, md, **kwargs)
