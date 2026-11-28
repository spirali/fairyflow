"""Runs a project's code as real Python modules, all of it or none of it (feature 029,
research R-04).

Each load imports every project module afresh, with `prologue.py` as the module `prologue`.
What the code registers is staged and committed only when all of it ran, so a failed load
leaves the last good one in place. Only trusted code is ever loaded; the project folder is on
Python's path from the first load on, never before.
"""

import importlib
import importlib.abc
import importlib.machinery
import importlib.util
import linecache
import os
import sys
from dataclasses import dataclass, field
from pathlib import Path

from fairyflow import _native

ENTRY = "prologue"
# Modules a project file may not take the place of while code loads: the editor is in the
# middle of using them.
_KEPT = frozenset({"builtins", "fairyflow", "importlib", "encodings", "sys"})

# The project folder whose code was last made importable, and the finder for it.
_root: str | None = None
_finder = None


@dataclass
class LoadResult:
    error: BaseException | None = None
    warnings: list[str] = field(default_factory=list)
    # The prologue's public top-level names, after a successful load.
    exported: dict = field(default_factory=dict)
    # There is no prologue.py: what an earlier load registered is gone.
    no_code: bool = False


class _SourceOnly(importlib.machinery.SourceFileLoader):
    """Compiles a project module from its source every time. Python's byte code cache trusts a
    file's size and time to the second, which a quick second save can leave as they were; and
    nothing is written into the project."""

    def get_code(self, fullname):
        path = self.get_filename(fullname)
        return compile(self.get_data(path), path, "exec", dont_inherit=True)


class _ProjectFinder(importlib.abc.MetaPathFinder):
    def __init__(self, root: str):
        self.root = root

    def find_spec(self, fullname, path=None, target=None):
        spec = importlib.machinery.PathFinder.find_spec(fullname, path, target)
        if (
            spec is None
            or not isinstance(spec.loader, importlib.machinery.SourceFileLoader)
            or not _native.is_project_code(self.root, spec.origin)
        ):
            return None
        spec.loader = _SourceOnly(spec.loader.name, spec.origin)
        return spec


def activate(root: str) -> None:
    """Makes the project's modules importable, ahead of installed modules of the same name."""
    global _root, _finder
    if _root is not None and _root != root:
        forget()
    if _finder is None:
        _finder = _ProjectFinder(root)
        found = importlib.machinery.PathFinder
        at = sys.meta_path.index(found) if found in sys.meta_path else len(sys.meta_path)
        sys.meta_path.insert(at, _finder)
    _root = root
    if not sys.path or sys.path[0] != root:
        _remove_path(root)
        sys.path.insert(0, root)


def deactivate() -> None:
    """Stops project modules being imported. Those already loaded stay."""
    global _finder
    if _finder is not None:
        sys.meta_path.remove(_finder)
        _finder = None
    if _root is not None:
        _remove_path(_root)


def forget() -> None:
    """Deactivates, and drops every module of the project."""
    global _root
    deactivate()
    if _root is not None:
        _take_project_modules(_root)
    _root = None


def _remove_path(root: str) -> None:
    sys.path[:] = [entry for entry in sys.path if entry != root]


def _is_project_module(root: str, name: str, module) -> bool:
    # The editor itself is never reloaded, even from a project that holds its source.
    if name in ("__main__", "fairyflow") or name.startswith("fairyflow."):
        return False
    prefix = root + os.sep
    file = getattr(module, "__file__", None)
    if isinstance(file, str):
        return file.startswith(prefix) and _native.is_project_code(root, file)
    # A folder without `__init__.py` has no file, yet keeps its submodules as attributes.
    try:
        folders = list(getattr(module, "__path__", ()))
    except Exception:
        return False
    return file is None and any(
        folder.startswith(prefix) and _native.is_project_code(root, os.path.join(folder, "_.py"))
        for folder in folders
    )


def _take_project_modules(root: str) -> dict:
    """Removes the project's modules from `sys.modules`, and returns them."""
    # All are found before any is removed: a folder module's path is worked out from its
    # parent in `sys.modules`.
    found = [
        name
        for name, module in list(sys.modules.items())
        if name == ENTRY or _is_project_module(root, name, module)
    ]
    return {name: sys.modules.pop(name) for name in found}


def _shadowing(root: str) -> list[tuple[str, str]]:
    """`(module name, project path)` for each of the project's top-level modules that hides an
    installed module of the same name."""
    names: dict[str, str] = {}
    for relative, _ in _native.project_code_files(root):
        first, slash, _ = relative.partition("/")
        name = first if slash else first.removesuffix(".py")
        if name.isidentifier() and name != ENTRY:
            names.setdefault(name, f"{first}/" if slash else first)
    elsewhere = [e for e in sys.path if os.path.realpath(e or os.getcwd()) != root]
    return [
        (name, path)
        for name, path in sorted(names.items())
        if name in sys.stdlib_module_names
        or importlib.machinery.PathFinder.find_spec(name, elsewhere) is not None
    ]


def _take_modules(names: set[str]) -> dict:
    """Removes the modules called `names`, and their submodules, and returns them."""
    return {
        name: sys.modules.pop(name)
        for name in list(sys.modules)
        if name.partition(".")[0] in names
    }


def load(root, doc, registries) -> LoadResult:
    """Loads `<root>/prologue.py` and what it imports, and commits what that registers into
    `registries`. On failure nothing changes. The document cannot be changed meanwhile."""
    root = str(Path(root).resolve())
    activate(root)
    prologue = os.path.join(root, f"{ENTRY}.py")
    present = os.path.isfile(prologue) and _native.is_project_code(root, prologue)
    result = LoadResult(no_code=not present)
    before = _take_project_modules(root)
    hiding = _shadowing(root)
    result.warnings = [
        f"{path} hides the installed module \"{name}\" for this project's code"
        for name, path in hiding
    ]
    # The project's file wins while its code loads, though the editor has the other one.
    shadowed = {n for n, _ in hiding if n not in _KEPT and n not in sys.builtin_module_names}
    installed = _take_modules(shadowed)
    importlib.invalidate_caches()
    linecache.checkcache()
    for registry in registries:
        registry.begin_stage()
    try:
        doc.set_read_only(True)
        try:
            if present:
                code = _SourceOnly(ENTRY, prologue)
                spec = importlib.util.spec_from_file_location(ENTRY, prologue, loader=code)
                module = importlib.util.module_from_spec(spec)
                sys.modules[ENTRY] = module
                code.exec_module(module)
                result.exported = {
                    name: value
                    for name, value in vars(module).items()
                    if not name.startswith("_")
                }
        finally:
            doc.set_read_only(False)
    except BaseException as error:
        result.error = error
        for registry in registries:
            registry.abort()
        _take_project_modules(root)
        _take_modules(shadowed)
        sys.modules.update(installed)
        sys.modules.update(before)
        return result
    # The editor goes on with the installed modules; project code keeps the ones it imported.
    _take_modules(shadowed)
    sys.modules.update(installed)
    for registry in registries:
        registry.commit()
    return result
