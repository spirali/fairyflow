"""Runs console commands. Used from one dedicated thread."""

import builtins
import contextlib
import re
import rlcompleter
import traceback
from pathlib import Path

from ff2.console import api, functions, preview, prologue

OUTPUT_LIMIT = 64 * 1024
COMPLETION_LIMIT = 200
CONSOLE_FILES = str(Path(__file__).parent)
TOKEN = re.compile(r"[^\W\d][\w.]*$")


class _Output:
    """Collects printed text, keeping only the first part of very long output."""

    def __init__(self):
        self.parts: list[str] = []
        self.size = 0
        self.truncated = False

    def write(self, text: str) -> int:
        remaining = OUTPUT_LIMIT - self.size
        if len(text) > remaining:
            self.truncated = True
        kept = text[: max(remaining, 0)]
        self.parts.append(kept)
        self.size += len(kept)
        return len(text)

    def flush(self) -> None:
        pass

    def text(self) -> str:
        note = "\n… output cut off" if self.truncated else ""
        return "".join(self.parts) + note


def _format_error(error: BaseException) -> str:
    details = traceback.TracebackException.from_exception(error)
    raised_by_console = bool(details.stack) and details.stack[-1].filename.startswith(CONSOLE_FILES)
    details.stack = traceback.StackSummary.from_list(
        [f for f in details.stack if not f.filename.startswith(CONSOLE_FILES)]
    )
    # An error the console raised about its own arguments is one line: the
    # author's command is what failed, so its frame adds nothing (FR-024).
    if raised_by_console and all(f.filename == "<console>" for f in details.stack):
        return "".join(details.format_exception_only()).rstrip()
    return "".join(details.format()).rstrip()


class AmbiguousName(NameError):
    """A bare name that several elements have, in different groups."""


class ConsoleGlobals(dict):
    """The names a command runs with. Console names and the author's own variables are real
    entries, so they win. A name that is neither is looked up among the scene's elements as it is
    used, after which Python's builtins are tried: `print` can name an element and still print
    until it does (feature 017, R-14)."""

    ctx: "api.Context | None" = None

    def __missing__(self, name: str):
        ctx = self.ctx
        if ctx is None or name.startswith("__") or hasattr(builtins, name):
            raise KeyError(name)
        scene = ctx.doc.current_scene()
        found = ctx.doc.elements_named(scene, name)
        if not found:
            # Commands the editor builds still name elements by their internal ID, which keeps
            # working after a rename. People are shown names instead (T069).
            if name in ctx.doc.all_element_ids(scene):
                return api.Element(ctx, scene, name)
            raise KeyError(name)
        if len(found) == 1:
            return api.Element(ctx, scene, found[0][0])
        paths = ", ".join(path for _, path in found)
        raise AmbiguousName(f'"{name}" is ambiguous: {paths}')


class Runtime:
    def __init__(self, root):
        self.root = Path(root)
        self.ctx = api.Context()
        self.namespace = ConsoleGlobals({"__name__": "__console__", "__builtins__": builtins})
        self.bound: dict = {}
        self.functions = functions.REGISTRY

    # ---- names ----------------------------------------------------------

    def _bind(self, ctx: api.Context) -> dict:
        self.namespace.ctx = ctx
        names = api.bindings(ctx)
        names["undo"] = self._undo
        names["redo"] = self._redo
        names["reload_prologue"] = self._reload_prologue
        for name, value in self.bound.items():
            if name not in names and self.namespace.get(name) is value:
                del self.namespace[name]
        self.namespace.update(names)
        self.bound = names
        return names

    def _check_bindings(self) -> None:
        changed = [n for n, v in self.bound.items() if self.namespace.get(n) is not v]
        if changed:
            self.namespace.update({n: self.bound[n] for n in changed})
            name = changed[0]
            raise ValueError(f'"{name}" belongs to the console and cannot be reassigned')

    def _undo(self) -> None:
        """Undoes the last change once this command has finished, as Ctrl+Z does."""
        self.ctx.request = "undo"

    def _redo(self) -> None:
        """Redoes the last undone change once this command has finished, as Ctrl+Shift+Z does."""
        self.ctx.request = "redo"

    def _reload_prologue(self) -> None:
        """Runs the project's prologue.py again, so your latest edits to it take effect.

        Running it this way counts as approving the file's current version."""
        data = self._prologue_path().read_bytes()
        prologue.approve(self.root, data)
        self._execute_prologue(data, self.ctx.doc)

    # ---- running --------------------------------------------------------

    def run(self, text: str, doc) -> dict:
        self.ctx.begin(doc)
        self._bind(self.ctx)
        output = _Output()
        result = {"status": "ok"}
        try:
            with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                exec(compile(text, "<console>", "exec"), self.namespace)
            self._check_bindings()
            if self.ctx.request in ("undo", "redo") and doc.op_count() > 0:
                raise ValueError(f"{self.ctx.request}() cannot be combined with other edits")
            result["summary"] = self.ctx.summary()
            result["request"] = self.ctx.request
            result["open"] = self.ctx.open_scene
            result["selection"] = self.ctx.finished_selection()
        except KeyboardInterrupt:
            result = {"status": "interrupted"}
        except SystemExit:
            result = {"status": "error", "error": "exit() is not available in the console"}
        except BaseException as error:
            result = {"status": "error", "error": _format_error(error)}
        result["output"] = output.text()
        return result

    def dry_run(self, text: str, doc) -> str | None:
        """Runs a GUI-built command on a copy of the document, in a fresh namespace so nothing
        it binds stays behind. Returns the error the console would show, or None."""
        ctx = api.Context()
        ctx.begin(doc)
        namespace = ConsoleGlobals({"__builtins__": __builtins__, **api.bindings(ctx)})
        namespace.ctx = ctx
        try:
            with contextlib.redirect_stdout(_Output()), contextlib.redirect_stderr(_Output()):
                exec(compile(text, "<dry run>", "exec"), namespace)
        except KeyboardInterrupt:
            return "Interrupted"
        except BaseException as error:
            return _format_error(error)
        return None

    # ---- typing aids ----------------------------------------------------

    def preview(self, text: str, doc) -> list[str]:
        ctx = api.Context()
        ctx.begin(doc)
        try:
            values = preview.evaluate(text, {**api.bindings(ctx), **api.element_names(ctx)})
        except KeyboardInterrupt:
            raise
        except BaseException:
            return []
        current = doc.current_scene()
        found: dict[str, None] = {}
        for scene, element in ctx.touched:
            if scene == current and (scene, element) not in ctx.created:
                found[element] = None
        for value in values:
            items = value if isinstance(value, api.Collection) else [value]
            for item in items:
                if (
                    isinstance(item, api.Element)
                    and item._scene == current
                    and (item._scene, item._id) not in ctx.created
                ):
                    found[item._id] = None
        return list(found)

    def complete(self, text: str, cursor: int, doc) -> tuple[int, list[str]]:
        self.ctx.begin(doc)
        self._bind(self.ctx)
        before = text[:cursor]
        match = TOKEN.search(before)
        if not match:
            return (cursor, [])
        token = match.group()
        completer = rlcompleter.Completer({**self.namespace, **api.element_names(self.ctx)})
        items: list[str] = []
        with contextlib.suppress(Exception):
            while len(items) < COMPLETION_LIMIT:
                item = completer.complete(token, len(items))
                if item is None:
                    break
                items.append(item)
        return (match.start(), sorted(set(items)))

    # ---- prologue.py ----------------------------------------------------

    def _prologue_path(self) -> Path:
        return self.root / "prologue.py"

    def _execute_prologue(self, data: bytes, doc) -> None:
        # Functions the prologue registered last time go, so a removed one is really gone.
        self.functions.unregister_prologue()
        doc.set_read_only(True)
        self.functions.running_prologue = True
        try:
            exec(compile(data, "prologue.py", "exec"), self.namespace)
        finally:
            self.functions.running_prologue = False
            doc.set_read_only(False)

    def check_prologue(self) -> tuple[str, str | None, str | None]:
        path = self._prologue_path()
        try:
            data = path.read_bytes()
        except FileNotFoundError:
            return ("missing", None, None)
        hashed = prologue.digest(data)
        if prologue.is_approved(self.root, data):
            return ("approved", hashed, None)
        return ("ask", hashed, str(path))

    def load_prologue(self, hashed: str, remember: bool, doc) -> tuple[str, str | None]:
        output = _Output()
        self.ctx.begin(doc)
        self._bind(self.ctx)
        try:
            # The same bytes are checked and run.
            data = self._prologue_path().read_bytes()
            # An empty hash: the editor's own save, run as it is on disk (feature 012, Q3).
            if hashed and prologue.digest(data) != hashed:
                raise RuntimeError(
                    "prologue.py changed after it was checked. Run reload_prologue() to load it."
                )
            if remember:
                prologue.approve(self.root, data)
            with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                self._execute_prologue(data, doc)
            self._check_bindings()
        except KeyboardInterrupt:
            return (output.text(), "prologue.py was interrupted")
        except BaseException as error:
            return (output.text(), _format_error(error))
        return (output.text(), None)
