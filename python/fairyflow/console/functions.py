"""Python functions that expressions can call (feature 021).

`@ff.function` registers a function here. The editor's evaluator reaches it through the native
`PyCalls`, which looks names up in the one `REGISTRY` and runs them with `Registry.invoke`.
"""

import contextlib
import threading

from . import errors
from .checks import NAME

ORIGINS = ("prologue", "console")
KEYWORDS = frozenset({"and", "or", "not", "true", "false"})
GUARD_MESSAGE = (
    "expression functions cannot read or change the document; pass what you need as arguments"
)


class CycleError(RuntimeError):
    """Reading a member of an element would make the bound property depend on itself."""


class MissingFunction(LookupError):
    """No function is registered under the name."""


class _State(threading.local):
    depth = 0


_state = _State()


def in_function() -> bool:
    """Whether the current thread is running inside an expression function."""
    return _state.depth > 0


def guard() -> None:
    """Refuses document access from inside an expression function (FR-009)."""
    if _state.depth > 0:
        raise RuntimeError(GUARD_MESSAGE)


class Registry:
    """The registered functions, their origins and generations."""

    def __init__(self):
        self._functions: dict = {}
        self._origins: dict[str, str] = {}
        self._generations: dict[str, int] = {}
        self._counter = 0
        # While project code loads, what it registers (name to function) and the console's
        # functions it removes; both are None otherwise.
        self._staged: dict | None = None
        self._staged_removals: set[str] = set()
        # Called with the name after every change. The native side sets it to redraw.
        self.on_change = None
        # What the editor tells the author about a console-registered function.
        self.note = None
        # Set by the native side: the call and hit counts of the result cache.
        self.stats_source = None
        # The project folder, to say where in its code a function failed.
        self.source_root = None

    def _builtins(self) -> frozenset:
        from fairyflow import _native

        return frozenset(_native.BUILTIN_FUNCTIONS)

    def begin_stage(self) -> None:
        """Starts collecting what project code registers, leaving the live functions as they
        are until `commit()` (feature 029, R-04)."""
        self._staged = {}
        self._staged_removals = set()

    def commit(self) -> None:
        """Replaces every function project code registered before with what was staged, in one
        step, then reports each name added, replaced or removed."""
        staged, removals = self._staged or {}, self._staged_removals
        self.abort()
        gone = [n for n, o in self._origins.items() if o == "prologue" or n in removals]
        for name in gone:
            del self._functions[name]
            del self._origins[name]
        for name, fn in staged.items():
            self._functions[name] = fn
            self._origins[name] = "prologue"
        changed = list(dict.fromkeys([*gone, *staged]))
        for name in changed:
            self._counter += 1
            self._generations[name] = self._counter
        # Reported once the tables are complete, so no one sees half of a load.
        for name in changed:
            self._changed(name)

    def abort(self) -> None:
        """Drops what was staged."""
        self._staged = None
        self._staged_removals = set()

    def register(self, name: str, fn, origin: str | None = None) -> str:
        """Registers `fn`, and returns where it came from: `"prologue"` or `"console"`."""
        if not isinstance(name, str) or not NAME.match(name):
            raise ValueError(f"{name!r} is not a valid function name")
        if name in KEYWORDS:
            raise ValueError(f"{name!r} is not a valid function name")
        if name in self._builtins():
            raise ValueError(f"`{name}` is a built-in expression function and cannot be replaced")
        if not callable(fn):
            raise TypeError(f"register_function(): {fn!r} is not callable")
        if origin is None:
            origin = "console" if self._staged is None else "prologue"
        if self._staged is not None and origin == "prologue":
            self._staged[name] = fn
            return origin
        self._counter += 1
        self._functions[name] = fn
        self._origins[name] = origin
        self._generations[name] = self._counter
        self._changed(name)
        return origin

    def unregister(self, name: str) -> None:
        if self._staged is not None:
            if self._staged.pop(name, None) is not None:
                return
            if name in self._functions:
                self._staged_removals.add(name)
                return
        if name not in self._functions:
            raise KeyError(f"no function named {name!r}")
        del self._functions[name]
        del self._origins[name]
        self._counter += 1
        self._generations[name] = self._counter
        self._changed(name)

    def get(self, name: str):
        return self._functions.get(name)

    def names(self) -> list[str]:
        return list(self._functions)

    def origins(self) -> dict[str, str]:
        return dict(self._origins)

    def origin(self, name: str) -> str | None:
        return self._origins.get(name)

    def generation(self, name: str) -> int:
        """Bumped on every registration and removal of `name`."""
        return self._generations.get(name, 0)

    def stats(self) -> dict:
        """`{name: {"calls": n, "hits": n}}` since each function was registered."""
        return self.stats_source() if self.stats_source is not None else {}

    def _changed(self, name: str) -> None:
        if self.on_change is not None:
            self.on_change(name)

    def invoke(self, fn, args: tuple):
        """Runs `fn` as an expression function: document access is refused meanwhile."""
        _state.depth += 1
        try:
            return fn(*args)
        except BaseException as error:
            found = errors.innermost(error, self.source_root)
            if found is not None:
                # Some exceptions take no new attributes.
                with contextlib.suppress(AttributeError):
                    error._fairyflow_location = found
            raise
        finally:
            _state.depth -= 1


REGISTRY = Registry()
