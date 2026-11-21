"""Python functions that expressions can call (feature 021).

`@ff2.function` registers a function here. The editor's evaluator reaches it through the native
`PyCalls`, which looks names up in the one `REGISTRY` and runs them with `Registry.invoke`.
"""

import re
import threading

NAME = re.compile(r"^[^\W\d]\w*$")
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
        # Set while the prologue runs, so functions it registers are removed when it reloads.
        self.running_prologue = False
        # Called with the name after every change. The native side sets it to redraw.
        self.on_change = None
        # What the editor tells the author about a console-registered function.
        self.note = None
        # Set by the native side: the call and hit counts of the result cache.
        self.stats_source = None

    def _builtins(self) -> frozenset:
        from ff2 import _native

        return frozenset(_native.BUILTIN_FUNCTIONS)

    def register(self, name: str, fn, origin: str | None = None) -> None:
        if not isinstance(name, str) or not NAME.match(name):
            raise ValueError(f"{name!r} is not a valid function name")
        if name in KEYWORDS:
            raise ValueError(f"{name!r} is not a valid function name")
        if name in self._builtins():
            raise ValueError(f"`{name}` is a built-in expression function and cannot be replaced")
        if not callable(fn):
            raise TypeError(f"register_function(): {fn!r} is not callable")
        if origin is None:
            origin = "prologue" if self.running_prologue else "console"
        self._counter += 1
        self._functions[name] = fn
        self._origins[name] = origin
        self._generations[name] = self._counter
        self._changed(name)

    def unregister(self, name: str) -> None:
        if name not in self._functions:
            raise KeyError(f"no function named {name!r}")
        del self._functions[name]
        del self._origins[name]
        self._counter += 1
        self._generations[name] = self._counter
        self._changed(name)

    def unregister_prologue(self) -> None:
        """Removes every function the prologue registered, before it runs again."""
        for name in [n for n, o in self._origins.items() if o == "prologue"]:
            self.unregister(name)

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
        finally:
            _state.depth -= 1


REGISTRY = Registry()
