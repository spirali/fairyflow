"""Runs console commands. Used from one dedicated thread."""

import ast
import builtins
import codeop
import contextlib
import re
import rlcompleter
import traceback
from pathlib import Path

from ff2.console import api, preview, prologue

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


def _shorten(text: str) -> str:
    return text if len(text) <= OUTPUT_LIMIT else text[:OUTPUT_LIMIT] + "\n… output cut off"


def _format_error(error: BaseException) -> str:
    details = traceback.TracebackException.from_exception(error)
    details.stack = traceback.StackSummary.from_list(
        [f for f in details.stack if not f.filename.startswith(CONSOLE_FILES)]
    )
    return "".join(details.format()).rstrip()


class Runtime:
    def __init__(self, root):
        self.root = Path(root)
        self.ctx = api.Context()
        self.namespace: dict = {"__name__": "__console__", "__builtins__": builtins}
        self.bound: dict = {}

    # ---- names ----------------------------------------------------------

    def _bind(self, ctx: api.Context) -> dict:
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
        self.ctx.request = "undo"

    def _redo(self) -> None:
        self.ctx.request = "redo"

    def _reload_prologue(self) -> None:
        data = self._prologue_path().read_bytes()
        prologue.approve(self.root, data)
        self._execute_prologue(data, self.ctx.doc)

    # ---- running --------------------------------------------------------

    def is_complete(self, text: str) -> bool:
        """Like a Python prompt, except that one line that parses is enough."""
        try:
            if codeop.compile_command(text, "<console>", "single") is not None:
                return True
        except (SyntaxError, ValueError, OverflowError):
            return True
        if "\n" in text.rstrip():
            return False
        try:
            compile(text, "<console>", "exec")
        except (SyntaxError, ValueError, OverflowError):
            return False
        return True

    def _execute(self, text: str):
        tree = ast.parse(text, "<console>", "exec")
        final = None
        if tree.body and isinstance(tree.body[-1], ast.Expr):
            final = ast.Expression(tree.body.pop().value)
        exec(compile(tree, "<console>", "exec"), self.namespace)
        if final is not None:
            return eval(compile(final, "<console>", "eval"), self.namespace)
        return None

    def run(self, text: str, doc) -> dict:
        self.ctx.begin(doc)
        self._bind(self.ctx)
        output = _Output()
        result = {"status": "ok"}
        try:
            with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                value = self._execute(text)
            self._check_bindings()
            if self.ctx.request and doc.op_count() > 0:
                raise ValueError(f"{self.ctx.request}() cannot be combined with other edits")
            if value is not None:
                result["value"] = _shorten(repr(value))
            result["summary"] = self.ctx.summary()
            result["request"] = self.ctx.request
            result["open"] = self.ctx.open_scene
        except KeyboardInterrupt:
            result = {"status": "interrupted"}
        except SystemExit:
            result = {"status": "error", "error": "exit() is not available in the console"}
        except BaseException as error:
            result = {"status": "error", "error": _format_error(error)}
        result["output"] = output.text()
        return result

    # ---- typing aids ----------------------------------------------------

    def preview(self, text: str, doc) -> list[str]:
        ctx = api.Context()
        ctx.begin(doc)
        try:
            value = preview.evaluate(text, api.bindings(ctx))
        except KeyboardInterrupt:
            raise
        except BaseException:
            return []
        current = doc.current_scene()
        found: dict[str, None] = {}
        for scene, element in ctx.touched:
            if scene == current and (scene, element) not in ctx.created:
                found[element] = None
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
        completer = rlcompleter.Completer(self.namespace)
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
        doc.set_read_only(True)
        try:
            exec(compile(data, "prologue.py", "exec"), self.namespace)
        finally:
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
            if prologue.digest(data) != hashed:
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
