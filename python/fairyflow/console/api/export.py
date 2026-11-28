"""Exporting the talk: the package the player plays, and a PDF."""

from __future__ import annotations

import os
import typing

from fairyflow import _native

if typing.TYPE_CHECKING:  # what `_LATE` hands over at run time, and names only annotations use
    from ._common import Context


def _path_text(member: str, example: str, value) -> str | None:
    if value is None:
        return None
    text = os.fspath(value) if isinstance(value, os.PathLike) else value
    if not isinstance(text, str):
        raise TypeError(
            f'{member}: path must be a path such as "{example}", got {value!r} '
            f"({type(value).__name__})"
        )
    return text


def _export(ctx: Context, member: str, kind: str, path: str | None):
    """Runs an export and prints its warnings. Returns the report's values."""
    if ctx.dry_run:
        raise RuntimeError(f"{member}: the preview does not export")
    report = ctx.doc.export(kind, path)
    path, size, scenes, stops, calls, warnings = report
    return path, f"{size / 1e6:.1f} MB", scenes, stops, calls, warnings


def _report(line: str, calls: int, warnings) -> None:
    if calls:
        line += f", {calls} function call{'' if calls == 1 else 's'} baked"
    print(line)
    for scene, message in warnings:
        print(f'warning: scene "{scene}": {message}')


def _export_package_function(ctx: Context):
    def export_package(path=None) -> str:
        """Writes the whole project to a single package that the player plays on any computer,
        and returns the path written.

        Without a `path` it writes `export/<project-folder>.ff2pkg` in the project folder; a
        relative path is relative to the project folder, and `.ff2pkg` is added when missing.
        The package holds every scene, image and font the talk uses, and the results of the
        Python functions its expressions call, so it plays without Python. If an image or font
        is missing, or a function fails, nothing is written and `ExportError` lists every
        problem. Exporting changes nothing in the project.

        ```python
        export_package()
        export_package("handout/talk.ff2pkg")
        ```
        """
        path = _path_text("export_package", "talk.ff2pkg", path)
        path, size, scenes, stops, calls, warnings = _export(ctx, "export_package", "package", path)
        line = (
            f"exported {scenes} scene{'' if scenes == 1 else 's'}, {stops} stops to "
            f"{path} ({size})"
        )
        _report(line, calls, warnings)
        return path

    return export_package


def _export_pdf_function(ctx: Context):
    def export_pdf(path=None) -> str:
        """Writes the talk as a PDF with one page for each stop, and returns the path written.

        A stop is a scene's start and the end of each of its segments, so a scene with two cues
        gives four pages. Text can be selected and searched, and shapes and SVG images stay
        sharp at any zoom. Without a `path` it writes `export/<project-folder>.pdf` in the
        project folder; a relative path is relative to the project folder, and `.pdf` is added
        when missing. Values that Python functions give are computed as for a package. If an
        image or font is missing, or a function fails, nothing is written and `ExportError`
        lists every problem. Exporting changes nothing in the project.

        ```python
        export_pdf()
        export_pdf("handout/talk.pdf")
        ```
        """
        path = _path_text("export_pdf", "talk.pdf", path)
        path, size, _, pages, calls, warnings = _export(ctx, "export_pdf", "pdf", path)
        _report(f"exported {pages} pages to {path} ({size})", calls, warnings)
        return path

    return export_pdf


def _export_bindings(ctx: Context) -> dict:
    """The console names for exporting."""
    return {
        "export_package": _export_package_function(ctx),
        "export_pdf": _export_pdf_function(ctx),
        "ExportError": _native.ExportError,
    }


# Names this module uses only while its code runs, from modules that also need it: the
# package gives them to it once every module is loaded (see `__init__.py`).
_LATE: dict[str, tuple[str, ...]] = {}
