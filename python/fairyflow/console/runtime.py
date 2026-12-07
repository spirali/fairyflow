"""Runs console commands. Used from one dedicated thread."""

import builtins
import contextlib
import json
import re
import rlcompleter
import sys
from pathlib import Path

from fairyflow._live import Live
from fairyflow.console import api, components, errors, functions, loader, preview, trust

OUTPUT_LIMIT = 64 * 1024
COMPLETION_LIMIT = 200
LOADING_MESSAGE = "reload_prologue() cannot be called while project code loads"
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


class _CodeFailed(Exception):
    """`reload_prologue()` failed: the load's own report is the command's error."""

    def __init__(self, text: str, locations: list):
        super().__init__(text)
        self.locations = locations


def _from_input(type_: str, value):
    """A parameter value as the generator receives it."""
    from .expr import ColorValue

    if type_.startswith("list:"):
        return [_from_input(type_[5:], item) for item in value]
    if type_ == "color":
        return ColorValue(value)
    if type_ == "point":
        return api.Point(*value)
    return value


def _generation_error(error: BaseException, root=None) -> dict:
    """The text of a failed generation, and the innermost line of the project's code."""
    text, locations = errors.describe(error, root)
    found = {"error": text}
    if locations:
        found["file"], found["line"] = locations[-1]
    return found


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
        if components.generating():
            raise NameError(
                f"name {name!r} is not defined (a generator cannot read other elements)"
            )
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
        self.components = components.REGISTRY
        self.functions.source_root = self.components.source_root = self.root
        # What the last successful load put into the console's names (R-07).
        self._exported: dict = {}
        self._loading = False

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
        api.project._set_current(names)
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

        Running it this way trusts the project's code."""
        if self._loading:
            raise RuntimeError(LOADING_MESSAGE)
        if not (self.root / "prologue.py").is_file():
            raise FileNotFoundError("this project has no prologue.py")
        trust.trust(self.root)
        result = self._load(self.ctx.doc)
        for warning in result.warnings:
            print(warning)
        outcome = {"trusted": True, "error": None, "locations": []}
        self.ctx.code_load = outcome
        if result.error is None:
            return
        if isinstance(result.error, KeyboardInterrupt):
            outcome["error"] = "prologue.py was interrupted"
            raise result.error
        text, locations = self._describe_load_error(result.error)
        outcome["error"], outcome["locations"] = text, locations
        raise _CodeFailed(text, locations)

    # ---- running --------------------------------------------------------

    def _run(self, text: str, doc) -> dict:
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
            result["side_effects"] = self.ctx.side_effects
            result["request"] = self.ctx.request
            result["open"] = self.ctx.open_scene
            result["selection"] = self.ctx.finished_selection()
        except KeyboardInterrupt:
            result = {"status": "interrupted"}
        except SystemExit:
            result = {"status": "error", "error": "exit() is not available in the console"}
        except _CodeFailed as error:
            result = {"status": "error", "error": str(error), "locations": error.locations}
        except BaseException as error:
            text, locations = errors.describe(error, self.root)
            result = {"status": "error", "error": text, "locations": locations}
        if self.ctx.code_load is not None:
            result["code_load"] = self.ctx.code_load
        result["output"] = output.text()
        return result

    def _dry_run(self, text: str, doc) -> str | None:
        """Runs a GUI-built command on a copy of the document, in a fresh namespace so nothing
        it binds stays behind. Returns the error the console would show, or None."""
        ctx = api.Context()
        ctx.dry_run = True
        ctx.begin(doc)
        namespace = ConsoleGlobals({"__builtins__": __builtins__, **api.bindings(ctx)})
        namespace.ctx = ctx
        try:
            with (
                contextlib.redirect_stdout(_Output()),
                contextlib.redirect_stderr(_Output()),
                api.project._using(api.bindings(ctx)),
            ):
                exec(compile(text, "<dry run>", "exec"), namespace)
        except KeyboardInterrupt:
            return "Interrupted"
        except BaseException as error:
            return errors.describe(error, self.root)[0]
        return None

    def run(self, text: str, doc) -> dict:
        with components.RUN_LOCK:
            return self._run(text, doc)

    def dry_run(self, text: str, doc) -> str | None:
        with components.RUN_LOCK:
            return self._dry_run(text, doc)

    def preview(self, text: str, doc) -> list[str]:
        with components.RUN_LOCK:
            return self._preview(text, doc)

    def complete(self, text: str, cursor: int, doc) -> tuple[int, list[str]]:
        with components.RUN_LOCK:
            return self._complete(text, cursor, doc)

    # ---- generators -----------------------------------------------------

    def generate(self, name: str, args: dict, w: float, h: float, doc) -> dict:
        """Runs generator `name` against the scratch document `doc`, which has one empty scene.

        Returns `{"added": [ids], "ports": [...]}`, or `{"error": text, "file": f, "line": n}`.
        The console's constructors work on `doc` meanwhile, and the names that would read the
        project or other elements refuse."""
        with components.RUN_LOCK:
            generator = self.components.get(name)
            if generator is None:
                return {"error": f"generator '{name}' is not registered"}
            ctx = self.ctx
            ctx.begin(doc)
            names = api.bindings(ctx)
            for refused in ("project", "slide", "playhead", "sel", "paste", "cue", "scene"):
                names[refused] = components.Refused(refused)
            names["Component"] = components.Refused("Component", components.NESTED_MESSAGE)
            names["scene"] = api.SceneRef(ctx, doc.current_scene())
            self.namespace.update(names)
            self.bound = names
            before = dict(api.project._CURRENT)
            api.project._set_current(names)
            context = components.GenContext(ctx, doc.current_scene(), w, h)
            output = _Output()
            components.state.generating = True
            try:
                with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                    values = {
                        spec.name: _from_input(spec.type, args[spec.name])
                        for spec in generator.params
                        if spec.name in args
                    }
                    generator.fn(context, **values)
                return {
                    "added": list(context._added),
                    "ports": list(context._ports),
                    "outputs": list(context._outputs),
                }
            except KeyboardInterrupt:
                return {"error": "the generator was interrupted"}
            except BaseException as error:
                return _generation_error(error, self.root)
            finally:
                components.state.generating = False
                context._close()
                api.project._set_current(before)

    def generate_json(self, name: str, args_json: str, w: float, h: float, doc) -> str:
        """`generate` with its arguments and its result as JSON text, for the native host."""
        return json.dumps(self.generate(name, json.loads(args_json), w, h, doc))

    # ---- typing aids ----------------------------------------------------

    def _preview(self, text: str, doc) -> list[str]:
        ctx = api.Context()
        ctx.begin(doc)
        try:
            names = api.bindings(ctx)
            with api.project._using(names):
                values = preview.evaluate(text, {**names, **api.element_names(ctx)})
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

    def _complete(self, text: str, cursor: int, doc) -> tuple[int, list[str]]:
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

    # ---- the project's code (feature 029) -------------------------------

    def check_trust(self) -> tuple[str, list[str], list[tuple[str, str]], bool]:
        """`(kind, files, changes, known)` of `trust.check` for this project."""
        with components.RUN_LOCK:
            found = trust.check(self.root)
        return (found.kind, found.files, found.changes, found.known)

    def load_code(self, give_trust: bool, doc) -> dict:
        """Loads the project's code, trusting it first when `give_trust` is set. The caller has
        made sure it is trusted otherwise."""
        with components.RUN_LOCK:
            self.ctx.begin(doc)
            self._bind(self.ctx)
            output = _Output()
            reply = {"error": None, "locations": [], "warnings": [], "no_code": False}
            try:
                if give_trust:
                    trust.trust(self.root)
                with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                    result = self._load(doc)
                reply["warnings"] = result.warnings
                reply["no_code"] = result.no_code and result.error is None
                if result.error is not None:
                    reply["error"], reply["locations"] = self._describe_load_error(result.error)
            except BaseException as error:
                reply["error"], reply["locations"] = self._describe_load_error(error)
            reply["output"] = output.text()
            return reply

    def withdraw_trust(self) -> None:
        """Forgets the trust in this project. What is loaded stays; nothing more is imported."""
        with components.RUN_LOCK:
            trust.withdraw(self.root)
            loader.deactivate()

    def record_fingerprints(self) -> None:
        with components.RUN_LOCK:
            trust.record(self.root)

    def _describe_load_error(self, error: BaseException) -> tuple[str, list]:
        if isinstance(error, KeyboardInterrupt):
            return "prologue.py was interrupted", []
        if isinstance(error, SystemExit):
            return "exit() is not available while project code loads", []
        return errors.describe(error, self.root)

    def _load(self, doc) -> loader.LoadResult:
        self._loading = True
        try:
            result = loader.load(self.root, doc, (self.functions, self.components))
        finally:
            self._loading = False
        if result.error is None:
            self._export(result.exported)
        return result

    def _export(self, names: dict) -> None:
        """Puts the prologue's names into the console, and takes out the ones it no longer has.
        The console's own names, and names the author gave a value, are left alone."""
        package = sys.modules["fairyflow"]
        found = {
            name: value
            for name, value in names.items()
            if name not in self.bound
            and name not in api.project._CONSOLE_NAMES
            and type(value) is not Live
            and value is not package
        }
        for name, value in self._exported.items():
            if name not in found and self.namespace.get(name) is value:
                del self.namespace[name]
        exported = {}
        for name, value in found.items():
            old = self._exported.get(name)
            if name not in self.namespace or self.namespace[name] is old:
                self.namespace[name] = exported[name] = value
        self._exported = exported
