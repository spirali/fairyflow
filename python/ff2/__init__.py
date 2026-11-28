"""Slide editor. `ff2` is a temporary name until the project is named.

Project code imports the console's names from here (feature 029): `from ff2 import Rect, scene`.
The names of the console's `ff2` are here too: `import ff2` then `@ff2.component`.
"""

# One stand-in for each name. (`ff2._live` is the module that defines them.)
_proxies: dict = {}


def __getattr__(name: str):
    # Nothing of the editor is loaded until a name is asked for. Private names and the
    # subpackages are the import system's business.
    if name.startswith("_") or name in ("console", "web"):
        raise AttributeError(f"module 'ff2' has no attribute {name!r}")
    from ff2.console.api.project import _CONSOLE_NAMES
    from ff2.console.expr import ff2 as namespace

    if name in _CONSOLE_NAMES and name != "ff2":
        found = _proxies.get(name)
        if found is None:
            from ff2._live import Live

            found = _proxies[name] = Live(name)
        return found
    if name == "ff2":
        return namespace
    try:
        return getattr(namespace, name)
    except AttributeError:
        raise AttributeError(f"module 'ff2' has no attribute {name!r}") from None
