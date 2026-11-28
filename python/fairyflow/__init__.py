"""FairyFlow: animated presentation slides.

Project code imports the console's names from here (feature 029): `from fairyflow import Rect, scene`.
The names of the console's `ff` are here too: `import fairyflow as ff` then `@ff.component`.
"""

# One stand-in for each name. (`fairyflow._live` is the module that defines them.)
_proxies: dict = {}


def __getattr__(name: str):
    if name == "__version__":
        from fairyflow._native import VERSION

        return VERSION
    # Nothing of the editor is loaded until a name is asked for. Private names and the
    # subpackages are the import system's business.
    if name.startswith("_") or name in ("console", "web"):
        raise AttributeError(f"module 'fairyflow' has no attribute {name!r}")
    from fairyflow.console.api.project import _CONSOLE_NAMES
    from fairyflow.console.expr import ff as namespace

    if name in _CONSOLE_NAMES and name != "ff":
        found = _proxies.get(name)
        if found is None:
            from fairyflow._live import Live

            found = _proxies[name] = Live(name)
        return found
    if name == "ff":
        return namespace
    try:
        return getattr(namespace, name)
    except AttributeError:
        raise AttributeError(f"module 'fairyflow' has no attribute {name!r}") from None
