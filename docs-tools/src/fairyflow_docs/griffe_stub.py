"""A griffe extension that prepares the stub `python/fairyflow/__init__.pyi` for the API reference.

- Functions that the stub declares only as overloads become documented functions. The stub
  declares `component` and `function` as two `@overload`s each, so code editors know that
  `@ff.component` hands the decorated function back. A stub may not add an implementation, and
  without one griffe keeps no function at all, so mkdocstrings would skip them. The function gets
  the last overload's signature and the docstring of the first overload that has one; the other
  overloads are shown above it.
- The package has no docstring. griffe takes it from `fairyflow/__init__.py`, which describes the
  package to its developers, and the pages that show `::: fairyflow` write their own introduction.
"""

from __future__ import annotations

import griffe


class StubForReference(griffe.Extension):
    def on_module_members(self, *, mod: griffe.Module, **kwargs) -> None:
        for name, overloads in list(mod.overloads.items()):
            if not overloads or name in mod.members:
                continue
            last = overloads[-1]
            documented = next((o for o in overloads if o.docstring), None)
            function = griffe.Function(
                name, lineno=last.lineno, endlineno=last.endlineno,
                parameters=last.parameters, returns=last.returns,
            )
            if documented is not None:
                function.docstring = griffe.Docstring(
                    documented.docstring.value, lineno=documented.docstring.lineno,
                    endlineno=documented.docstring.endlineno, parent=function,
                )
            function.overloads = overloads[:-1]
            mod.set_member(name, function)
            del mod.overloads[name]

    def on_package(self, *, pkg: griffe.Module, **kwargs) -> None:
        if pkg.name == "fairyflow":
            pkg.docstring = None
