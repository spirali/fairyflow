"""The console language: the objects a command works with (`Rect(...)`, `scene`, `playhead`, …).

The package is split by what the objects concern; this module offers every name the single
module offered, so `fairyflow.console.api.Element` and the rest are where they were.
"""

from __future__ import annotations

from importlib import import_module as _import_module

from ._common import *  # noqa: F403
from ._common import _inside_error  # noqa: F401
from ._fields import CONTAINERS, GROUPS, RUNS  # noqa: F401
from .collection import *  # noqa: F403
from .collection import _is_settable, _paste_function  # noqa: F401
from .element import *  # noqa: F403
from .export import (  # noqa: F401
    _export_package_function,
    _export_pdf_function,
    _export_bindings,
)
from .geometry import *  # noqa: F403
from .params import *  # noqa: F403
from .paths import *  # noqa: F403
from .project import *  # noqa: F403
from .project import _cue_function, _unwrap  # noqa: F401
from .scene import *  # noqa: F403
from .styles import Style, Styles  # noqa: F401
from .timeline import *  # noqa: F403
from .variables import *  # noqa: F403

_MODULES = (
    "_common", "_fields", "collection", "element", "export", "geometry", "members", "params",
    "paths", "project", "scene", "styles", "timeline", "variables",
)


def _link() -> None:
    """Gives each module the names it uses from the others only while its code runs. Modules that
    need each other cannot import each other's names when they load; once all are loaded, each
    is handed what it listed in `_LATE`."""
    for name in _MODULES:
        module = _import_module(f"{__name__}.{name}")
        for source, names in module._LATE.items():
            owner = _import_module(f"{__name__}.{source}")
            for member in names:
                setattr(module, member, getattr(owner, member))


_link()
