"""How errors read: the author's frames, with the project's files named from the project folder
(feature 029, research R-08)."""

import os
import traceback
from pathlib import Path

from fairyflow import _native

CONSOLE_FILES = str(Path(__file__).parent)
# The stand-ins for imported console names are the console's too.
_LIVE_FILE = str(Path(__file__).parents[1] / "_live.py")
# The import system's own frames, which sit between two project files.
_IMPORT_FRAMES = "<frozen importlib"


def project_path(root, filename: str) -> str | None:
    """`filename` from the project folder, when it is one of the project's code files."""
    if root is None or not os.path.isabs(filename):
        return None
    return _native.code_path(root, filename)


def innermost(error: BaseException, root) -> tuple[str, int] | None:
    """The innermost line of project code `error` passed through, if it passed any."""
    found = None
    step = error.__traceback__
    while step is not None:
        relative = project_path(root, step.tb_frame.f_code.co_filename)
        if relative is not None:
            found = (relative, step.tb_lineno)
        step = step.tb_next
    return found


def _hidden(filename: str) -> bool:
    return filename.startswith((CONSOLE_FILES, _IMPORT_FRAMES)) or filename == _LIVE_FILE


def _chain(details: traceback.TracebackException):
    """An error and those printed with it, in the order they are printed."""
    for earlier in (details.__cause__, details.__context__):
        if earlier is not None and (earlier is details.__cause__ or not details.__suppress_context__):
            yield from _chain(earlier)
    yield details
    for member in getattr(details, "exceptions", None) or ():
        yield from _chain(member)


def describe(error: BaseException, root=None) -> tuple[str, list[tuple[str, int]]]:
    """The text of `error` as the console shows it, and the places in project code it passes
    through as `(file, line)`, the innermost last."""
    from fairyflow.console import api

    inside = api._inside_error(error)
    if inside is not None:
        error = inside
    if isinstance(error, _native.ExportError):
        # The message is the report: what is missing or failed. The command's frame adds nothing.
        return f"ExportError: {error}", []
    details = traceback.TracebackException.from_exception(error)
    raised_by_console = bool(details.stack) and details.stack[-1].filename.startswith(CONSOLE_FILES)
    locations: list[tuple[str, int]] = []
    shown: dict[str, str] = {}

    def locate(filename: str, line) -> bool:
        relative = project_path(root, filename)
        if relative is None:
            return False
        shown[filename] = relative
        if line:
            locations.append((relative, int(line)))
        return True

    innermost_in_project = False
    for part in _chain(details):
        part.stack = traceback.StackSummary.from_list(
            [f for f in part.stack if not _hidden(f.filename)]
        )
        for frame in part.stack:
            in_project = locate(frame.filename, frame.lineno)
            if part is details:
                innermost_in_project = in_project
        # A syntax error's file is not a frame: it never ran.
        filename = getattr(part, "filename", None)
        if isinstance(filename, str):
            locate(filename, part.lineno)
    # An error the console raised about its own arguments is one line: the
    # author's command is what failed, so its frame adds nothing (FR-024).
    if raised_by_console and all(f.filename == "<console>" for f in details.stack):
        return "".join(details.format_exception_only()).rstrip(), []
    text = "".join(details.format())
    missing = getattr(error, "name", None)
    if type(error) is NameError and innermost_in_project and missing in api.project._CONSOLE_NAMES:
        line = "import fairyflow as ff" if missing == "ff" else f"from fairyflow import {missing}"
        only = "".join(details.format_exception_only())
        text = text.removesuffix(only) + f"NameError: name '{missing}' is not defined. Add: {line}"
    for filename, relative in shown.items():
        text = text.replace(f'File "{filename}"', f'File "{relative}"')
    return text.rstrip(), locations
