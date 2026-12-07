"""Expressions in the console (feature 017).

An `Expr` builds the text of an expression as you compute with it: `title.ref.y + 50` is the
expression `title.y + 50`, ready to store on a property. Elements appear in it as internal tokens
that the document turns into names when the expression is stored, so a console-made binding reads
the same as one typed by hand and copies and pastes like one.
"""

import functools
import inspect
import math
import re

from fairyflow import _native
from fairyflow.console import checks as _checks
from fairyflow.console import components as _components
from fairyflow.console import functions as _functions

# Binding strengths, from the loosest operator to a plain name or call.
_OR, _AND, _NOT, _CMP, _SUM, _PROD, _UNARY, _ATOM = 1, 2, 3, 4, 5, 6, 7, 9

TOKEN = re.compile("⟨([a-z]+[0-9]+)⟩")


def literal(value) -> str:
    """A plain Python value as expression text."""
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (int, float)):
        if isinstance(value, float) and not math.isfinite(value):
            raise ValueError("an expression cannot hold infinity or NaN")
        text = f"{value:.10f}".rstrip("0").rstrip(".") if isinstance(value, float) else str(value)
        return "0" if text in ("-0", "") else text
    if isinstance(value, str):
        escaped = value.replace("\\", "\\\\").replace('"', '\\"')
        return f'"{escaped}"'
    if hasattr(value, "x") and hasattr(value, "y") and type(value).__name__ == "Point":
        return f"({literal(value.x)}, {literal(value.y)})"
    if isinstance(value, (tuple, list)) and len(value) == 2:
        return f"({literal(value[0])}, {literal(value[1])})"
    raise TypeError(f"{value!r} cannot be part of an expression")


class Expr:
    """An expression: a value that depends on other things.

    Members, operators and functions build bigger expressions, and plain numbers, tuples and
    `Point`s mix in. Assign one to a property to bind it: `label.y = title.ref.y + 50`. Printing
    it shows the text that will be stored. Comparisons build expressions too, so an `Expr` cannot
    stand in a Python `if`.
    """

    __slots__ = ("_text", "_prec", "_scene_of")

    def __init__(self, text: str, prec: int = _ATOM, scene_of=None):
        self._text = text
        self._prec = prec
        self._scene_of = scene_of

    # ---- text -----------------------------------------------------------

    def _wrapped(self, least: int) -> str:
        return f"({self._text})" if self._prec < least else self._text

    def _named(self) -> str:
        """The text with element tokens written as names from the top level of the scene."""
        scene_of = self._scene_of
        if scene_of is None:
            return self._text
        ctx, scene = scene_of

        def name(match) -> str:
            try:
                return ctx.doc.path_of(scene, match.group(1))
            except LookupError:
                return match.group(1)

        return TOKEN.sub(name, self._text)

    def __str__(self) -> str:
        return self._named()

    def __repr__(self) -> str:
        return f'Expr("{self._named()}")'

    def __bool__(self):
        raise TypeError(
            "an expression cannot be used as True or False; use ff.if_(condition, a, b)"
        )

    __hash__ = None

    # ---- members and calls ----------------------------------------------

    def __getattr__(self, name: str) -> "Expr":
        if name.startswith("_"):
            raise AttributeError(name)
        return Expr(f"{self._wrapped(_ATOM)}.{name}", _ATOM, self._scene_of)

    def __call__(self, *arguments) -> "Expr":
        parts = ", ".join(_text(a) for a in arguments)
        return Expr(f"{self._wrapped(_ATOM)}({parts})", _ATOM, self._scene_of)

    # ---- operators ------------------------------------------------------

    def _binary(self, symbol: str, prec: int, left, right) -> "Expr":
        text = f"{_wrapped(left, prec)} {symbol} {_wrapped(right, prec + 1)}"
        return Expr(text, prec, self._scene_of)

    def __add__(self, other):
        # `x + -5` reads better as `x - 5`.
        if _checks.is_number(other) and other < 0:
            return self._binary("-", _SUM, self, -other)
        return self._binary("+", _SUM, self, other)

    def __radd__(self, other):
        return self._binary("+", _SUM, other, self)

    def __sub__(self, other):
        return self._binary("-", _SUM, self, other)

    def __rsub__(self, other):
        return self._binary("-", _SUM, other, self)

    def __mul__(self, other):
        return self._binary("*", _PROD, self, other)

    def __rmul__(self, other):
        return self._binary("*", _PROD, other, self)

    def __truediv__(self, other):
        return self._binary("/", _PROD, self, other)

    def __rtruediv__(self, other):
        return self._binary("/", _PROD, other, self)

    def __mod__(self, other):
        return self._binary("%", _PROD, self, other)

    def __rmod__(self, other):
        return self._binary("%", _PROD, other, self)

    def __neg__(self):
        return Expr(f"-{self._wrapped(_UNARY)}", _UNARY, self._scene_of)

    def __pos__(self):
        return self

    def __eq__(self, other):
        return self._binary("==", _CMP, self, other)

    def __ne__(self, other):
        return self._binary("!=", _CMP, self, other)

    def __lt__(self, other):
        return self._binary("<", _CMP, self, other)

    def __le__(self, other):
        return self._binary("<=", _CMP, self, other)

    def __gt__(self, other):
        return self._binary(">", _CMP, self, other)

    def __ge__(self, other):
        return self._binary(">=", _CMP, self, other)

    def __and__(self, other):
        return self._binary("and", _AND, self, other)

    def __or__(self, other):
        return self._binary("or", _OR, self, other)

    def __invert__(self):
        return Expr(f"not {self._wrapped(_NOT)}", _NOT, self._scene_of)


def _text(value) -> str:
    return value._text if isinstance(value, Expr) else literal(value)


def _wrapped(value, least: int) -> str:
    return value._wrapped(least) if isinstance(value, Expr) else _literal_wrapped(value, least)


def _literal_wrapped(value, least: int) -> str:
    text = literal(value)
    # A negative number is a unary expression.
    return f"({text})" if text.startswith("-") and least > _UNARY else text


def is_expr(value) -> bool:
    return isinstance(value, Expr)


# ---- what `definition()` returns -----------------------------------------


class Definition:
    """How a property gets its value: `Const`, `Keys` or `Bound`."""

    __slots__ = ()


class Const(Definition):
    """A property with one value, neither keyed nor bound."""

    __slots__ = {"value": "The value."}

    def __init__(self, value):
        self.value = value

    def __eq__(self, other):
        return isinstance(other, Const) and self.value == other.value

    __hash__ = None

    def __repr__(self) -> str:
        return f"Const({self.value!r})"


class Keys(Definition):
    """A keyed property: its value changes over time between keyframes."""

    __slots__ = {"count": "How many keys the property has."}

    def __init__(self, count: int):
        self.count = count

    def __eq__(self, other):
        return isinstance(other, Keys) and self.count == other.count

    __hash__ = None

    def __repr__(self) -> str:
        return f"Keys({self.count} keys)"


class Bound(Definition):
    """A property bound to an expression. It equals an `Expr` with the same text."""

    __slots__ = {
        "text": "The expression's text as stored, with element names: `title.bottom + 24`.",
        "functions": "The registered Python functions the expression calls, in order of appearance.",
    }

    def __init__(self, text: str, functions=()):
        self.text = text
        self.functions = tuple(functions)

    def __eq__(self, other):
        if isinstance(other, Bound):
            return self.text == other.text
        if isinstance(other, Expr):
            return self.text == other._named()
        return NotImplemented

    __hash__ = None

    def __str__(self) -> str:
        return self.text

    def __repr__(self) -> str:
        text = f'Expr("{self.text}")'
        if self.functions:
            names = ", ".join(f"`{name}`" for name in self.functions)
            noun = "function" if len(self.functions) == 1 else "functions"
            text += f" — calls Python {noun} {names}"
        return text


CALL = re.compile(r"(?<![.\w])([^\W\d]\w*)\s*\(")


def called_functions(text: str) -> list[str]:
    """The names of the external functions an expression text calls."""
    builtin = set(_native.BUILTIN_FUNCTIONS)
    found: list[str] = []
    for name in CALL.findall(text):
        if name not in builtin and name not in found:
            found.append(name)
    return found


# ---- ff.* and the short forms ---------------------------------------------


def _is_plain(value) -> bool:
    if isinstance(value, Expr):
        return False
    if isinstance(value, (tuple, list)):
        return all(_is_plain(v) for v in value)
    return True


def _builtin(name: str):
    """The expression language's own implementation of `name` on plain values (feature 024):
    the console and bound expressions give the same results and errors."""

    def plain(*arguments):
        result = _native.call_builtin(name, list(arguments))
        if isinstance(result, tuple):
            return _point(*result)
        if isinstance(result, str) and name == "mix":
            return ColorValue(result)
        if name in ("floor", "ceil", "round") and isinstance(result, float) and result.is_integer():
            return int(result)
        return result

    return plain


# The expression language's functions: their parameters and what they give. Angles are in
# radians, as in Python's `math`; `deg()` and `rad()` convert. Each is also `ff.<name>()`.
LANGUAGE_FUNCTIONS = {
    "sin": ("a", "The sine of the angle `a`, in radians."),
    "cos": ("a", "The cosine of the angle `a`, in radians."),
    "tan": ("a", "The tangent of the angle `a`, in radians."),
    "asin": ("x", "The angle, in radians, whose sine is `x`."),
    "acos": ("x", "The angle, in radians, whose cosine is `x`."),
    "atan": ("x", "The angle, in radians, whose tangent is `x`."),
    "atan2": ("y, x", "The angle, in radians, of the point `(x, y)` seen from `(0, 0)`. Note the order: `y` first."),
    "sqrt": ("x", "The square root of `x`. Fails for a negative `x`, because the result is not a finite number."),
    "pow": ("x, y", "`x` to the power `y`."),
    "abs": ("x", "`x` without its sign."),
    "floor": ("x", "`x` rounded down to a whole number."),
    "ceil": ("x", "`x` rounded up to a whole number."),
    "round": ("x", "`x` rounded to the nearest whole number; halves round away from zero."),
    "min": ("a, b, *more", "The smallest of two or more numbers."),
    "max": ("a, b, *more", "The largest of two or more numbers."),
    "clamp": ("x, low, high", "`x` limited to the range from `low` to `high`."),
    "lerp": ("a, b, t", "The value `t` of the way from `a` to `b`: `a` at 0, `b` at 1. `a` and `b` are two numbers or two points; `t` outside 0 to 1 goes beyond them."),
    "mix": ("a, b, t", "The color `t` of the way from color `a` to color `b`; `t` is clamped to 0 to 1: `mix(\"#000000\", accent, 0.5)`."),
    "deg": ("radians", "An angle in radians, in degrees."),
    "rad": ("degrees", "An angle in degrees, in radians."),
    "polar": ("r, angle", "The point at distance `r` from `(0, 0)` in the direction `angle` (radians): add it to a center, `hub.center + polar(200, rad(30))`."),
    "rotate": ("p, center, angle", "The point `p` turned by `angle` radians around `center`, clockwise on the slide because y grows downward."),
    "distance": ("a, b", "The distance between the points `a` and `b`."),
    "length": ("p", "The distance of the point `p` from `(0, 0)`."),
    "normalize": ("p", "The point `p` scaled to length 1, a direction. Fails for `(0, 0)`."),
}


def _language_signature(params: str) -> inspect.Signature:
    found = []
    for param in (p.strip() for p in params.split(",")):
        if param.startswith("*"):
            found.append(inspect.Parameter(param[1:], inspect.Parameter.VAR_POSITIONAL))
        else:
            found.append(inspect.Parameter(param, inspect.Parameter.POSITIONAL_OR_KEYWORD))
    return inspect.Signature(found)


def _function(name: str):
    """A language function: a number or `Point` when every argument is plain, else an `Expr`."""
    plain = _builtin(name)
    params, doc = LANGUAGE_FUNCTIONS[name]

    def call(*arguments):
        if all(_is_plain(a) for a in arguments):
            try:
                return plain(*arguments)
            except ValueError as error:
                raise ValueError(f"ff.{name}(): {error}") from None
        return Expr(f"{name}({', '.join(_text(a) for a in arguments)})", _ATOM)

    call.__name__ = name
    call.__doc__ = (
        f"{doc}\n\nGiven plain numbers or points it gives the value now; given a reference such as "
        f"`box.ref.x` it builds the expression `{name}(...)`."
    )
    call.__signature__ = _language_signature(params)
    return call


def _point(x, y):
    from fairyflow.console.api import Point

    return Point(x, y)


class ColorValue(str):
    """A color made with `ff.color`, so a variable gets the color type (a plain string is text)."""

    __slots__ = ()


class _Namespace:
    """`ff` in the console, and `import fairyflow as ff` in project code: the expression
    language's functions (`ff.sin`, `ff.polar`, …), and the decorators that register Python
    functions and component generators."""

    pi = math.pi
    tau = math.tau

    sin = staticmethod(_function("sin"))
    cos = staticmethod(_function("cos"))
    tan = staticmethod(_function("tan"))
    asin = staticmethod(_function("asin"))
    acos = staticmethod(_function("acos"))
    atan = staticmethod(_function("atan"))
    sqrt = staticmethod(_function("sqrt"))
    abs = staticmethod(_function("abs"))
    floor = staticmethod(_function("floor"))
    ceil = staticmethod(_function("ceil"))
    round = staticmethod(_function("round"))
    atan2 = staticmethod(_function("atan2"))
    pow = staticmethod(_function("pow"))
    min = staticmethod(_function("min"))
    max = staticmethod(_function("max"))
    clamp = staticmethod(_function("clamp"))
    lerp = staticmethod(_function("lerp"))
    mix = staticmethod(_function("mix"))
    deg = staticmethod(_function("deg"))
    rad = staticmethod(_function("rad"))
    polar = staticmethod(_function("polar"))
    rotate = staticmethod(_function("rotate"))
    distance = staticmethod(_function("distance"))
    length = staticmethod(_function("length"))
    normalize = staticmethod(_function("normalize"))

    @staticmethod
    def color(text):
        """A color value for a variable: `clock.vars.tint = ff.color("#f80")`."""
        if not isinstance(text, str):
            raise TypeError(f"ff.color(): text must be a string, got {text!r} ({type(text).__name__})")
        return ColorValue(text)

    # ---- Python functions in expressions (feature 021) --------------------

    @staticmethod
    def function(fn=None, *, name=None):
        """Registers a Python function that expressions can call.

        `@ff.function` registers under the function's name, `@ff.function(name="n")` under
        `n`. The function must give the same result for the same arguments and have no side
        effects. Called with plain values, it just runs; called with `.ref` values, it builds
        an expression: `dot.y = wave(rect.ref.x, 3)` binds `dot.y` to `wave(rect.x, 3)`."""

        def register(target):
            return _register(name or target.__name__, target)

        return register if fn is None else register(fn)

    @staticmethod
    def register_function(name, fn):
        """Registers `fn` under `name`, as `@ff.function(name=name)` does."""
        return _register(name, fn)

    @staticmethod
    def unregister_function(name):
        """Removes a registered function. Bindings that call it show a "missing function"
        problem and use their fallback values."""
        _functions.REGISTRY.unregister(name)

    @staticmethod
    def functions():
        """`{name: origin}` of every registered function. The origin is `"prologue"` or
        `"console"`."""
        return _functions.REGISTRY.origins()

    @staticmethod
    def function_stats():
        """`{name: {"calls": n, "hits": n}}` for each function, since it was registered. A hit
        is a result taken from the cache without calling the function."""
        return _functions.REGISTRY.stats()

    # ---- programmable components (feature 023) ---------------------------

    Color = ColorValue

    @property
    def Point(self):
        """The point type, for `p: ff.Point` parameters."""
        from fairyflow.console.api import Point

        return Point

    # What a generator's first parameter is, for `c: ff.GenContext`.
    GenContext = _components.GenContext

    @staticmethod
    def range(low, high):
        """`Annotated[float, ff.range(0, 80)]`: the values a number parameter accepts."""
        return _components.Range(low, high)

    @staticmethod
    def component(fn=None, *, name=None):
        """Registers a generator of components.

        The decorated function takes the context `c` and typed parameters with defaults, and
        builds elements: `c.add(Rect(...), at=(x, y))`. The editor runs it when a component is
        placed or its parameters or size change, and stores what it made."""

        def register(target):
            origin = _components.REGISTRY.register(name or target.__name__, target)
            if origin == "console":
                print(
                    f"`{name or target.__name__}` is defined only in the console and is lost when "
                    "the editor restarts. Put it in prologue.py to keep it."
                )
            target.__fairyflow_component__ = name or target.__name__
            return target

        return register if fn is None else register(fn)

    @staticmethod
    def register_component(name, fn):
        """Registers `fn` as a generator under `name`, as `@ff.component(name=name)` does."""
        return _namespace_component(name, fn)

    @staticmethod
    def unregister_component(name):
        """Removes a generator. Components made by it keep their children and are locked."""
        _components.REGISTRY.unregister(name)

    @staticmethod
    def components():
        """`{name: origin}` of every registered generator."""
        return _components.REGISTRY.origins()

    # The running command's context, set for each command (`api.project.bindings`).
    _ctx = None

    def stale(self):
        """The components of the open scene whose stored children differ from what their
        generator's current code makes. The editor finds them when a scene is first opened in a
        session; nothing changes until you update them."""
        from fairyflow.console.api import Element

        ctx = self._ctx
        scene = ctx.doc.current_scene()
        return [Element(ctx, scene, element) for element in ctx.doc.stale_in(scene)]

    def allow_break(self):
        """Lets this command go ahead where regenerating a component removes children or ports
        that arrows or expressions refer to; they then report the missing element. The editor
        writes it before a command whose "would break references" dialog you accepted."""
        self._ctx.doc.allow_break()

    def update_stale(self):
        """Generates every stale component of the open scene again with the current code, as one
        undo step. Prints how many it updated."""
        ctx = self._ctx
        scene = ctx.doc.current_scene()
        found = ctx.doc.stale_in(scene)
        for element in found:
            ctx.doc.regenerate(scene, element)
            ctx.touch(scene, element, "regenerated")
        if not found:
            print("no stale components in this scene")

    BUILTIN_FUNCTIONS = tuple(_native.BUILTIN_FUNCTIONS)
    CycleError = _functions.CycleError

    @staticmethod
    def if_(condition, a, b):
        """`if(condition, a, b)`: only the chosen branch is evaluated."""
        return Expr(f"if({_text(condition)}, {_text(a)}, {_text(b)})", _ATOM)

    @staticmethod
    def str(value):
        """The value as text."""
        return Expr(f"str({_text(value)})", _ATOM)


def _namespace_component(name, fn):
    _components.REGISTRY.register(name, fn)
    fn.__fairyflow_component__ = name
    return fn


ff = _Namespace()


def _first_scene(arguments):
    for argument in arguments:
        scene_of = getattr(argument, "_scene_of", None) if isinstance(argument, Expr) else None
        if scene_of is not None:
            return scene_of
    return None


def _register(name: str, fn):
    """Registers `fn`, and returns the wrapper that builds expressions from `.ref` arguments."""
    if _functions.REGISTRY.register(name, fn) == "console":
        print(
            f"`{name}` is defined only in the console and is lost when the editor restarts. "
            "Put it in prologue.py to keep it."
        )

    @functools.wraps(fn)
    def call(*arguments, **keywords):
        if all(_is_plain(a) for a in arguments):
            return fn(*arguments, **keywords)
        if keywords:
            raise TypeError(f"{name}() in an expression takes positional arguments only")
        text = ", ".join(_text(a) for a in arguments)
        return Expr(f"{name}({text})", _ATOM, _first_scene(arguments))

    call.__fairyflow_function__ = name
    return call


def expr(text: str) -> Expr:
    """An expression from text, such as `expr("title.y + 50")`. It is parsed when assigned."""
    if not isinstance(text, str):
        raise TypeError(f"expr(): text must be a string, got {text!r} ({type(text).__name__})")
    return Expr(text, _OR)


fill = Expr("fill")


def rel(fraction) -> Expr:
    """`rel(f)`: the fraction `f` of the parent's content box, for `w` and `h`."""
    from . import checks

    if not isinstance(fraction, Expr):
        checks.number("rel()", "fraction", fraction)
    return Expr(f"rel({_text(fraction)})", _ATOM)
