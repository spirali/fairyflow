"""The console names project code imports from `fairyflow` (feature 029, research R-06).

`scene`, `sel`, `Rect` and the rest are made for each command, generator run and code load. A
name imported once, when code loaded, must still mean the current one, so what is imported is a
stand-in that looks the name up every time it is used. This module imports nothing of the
editor, so `import fairyflow` stays light.
"""

import operator


class Live:
    """A stand-in for the console name it was made for. It passes `isinstance` checks as the
    object it stands for."""

    __slots__ = ("_live_name",)

    def __init__(self, name: str):
        object.__setattr__(self, "_live_name", name)

    def _live_target(self):
        from fairyflow.console.api.project import _CURRENT

        try:
            return _CURRENT[self._live_name]
        except KeyError:
            raise RuntimeError(
                f"`{self._live_name}` can be used only inside the editor"
            ) from None

    @property
    def __class__(self):
        try:
            return self._live_target().__class__
        except RuntimeError:
            return Live

    def __getattr__(self, name):
        # Tools look for special attributes on anything a module holds.
        if name.startswith("__"):
            try:
                target = self._live_target()
            except RuntimeError:
                raise AttributeError(name) from None
            return getattr(target, name)
        return getattr(self._live_target(), name)

    def __setattr__(self, name, value):
        setattr(self._live_target(), name, _plain(value))

    def __delattr__(self, name):
        delattr(self._live_target(), name)

    def __call__(self, *arguments, **keywords):
        return self._live_target()(
            *[_plain(a) for a in arguments], **{k: _plain(v) for k, v in keywords.items()}
        )

    def __repr__(self) -> str:
        try:
            return repr(self._live_target())
        except RuntimeError:
            return f"<ff.{self._live_name}>"

    def __dir__(self):
        return dir(self._live_target())

    def __instancecheck__(self, instance):
        return isinstance(instance, self._live_target())

    def __subclasscheck__(self, subclass):
        return issubclass(subclass, self._live_target())


def _plain(value):
    return value._live_target() if type(value) is Live else value


def _forward(function):
    def method(self, *others):
        return function(self._live_target(), *[_plain(o) for o in others])

    return method


def _reflected(function):
    def method(self, other):
        return function(_plain(other), self._live_target())

    return method


for _name, _function in {
    "__str__": str, "__format__": format, "__bool__": bool, "__hash__": hash,
    "__len__": len, "__iter__": iter, "__contains__": operator.contains,
    "__getitem__": operator.getitem, "__setitem__": operator.setitem,
    "__delitem__": operator.delitem, "__eq__": operator.eq, "__ne__": operator.ne,
    "__lt__": operator.lt, "__le__": operator.le, "__gt__": operator.gt, "__ge__": operator.ge,
    "__neg__": operator.neg, "__pos__": operator.pos, "__invert__": operator.invert,
}.items():
    setattr(Live, _name, _forward(_function))

for _name, _function in {
    "add": operator.add, "sub": operator.sub, "mul": operator.mul,
    "truediv": operator.truediv, "mod": operator.mod, "and": operator.and_,
    "or": operator.or_,
}.items():
    setattr(Live, f"__{_name}__", _forward(_function))
    setattr(Live, f"__r{_name}__", _reflected(_function))
