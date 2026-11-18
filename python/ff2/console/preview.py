"""Decides what may run while the author types, and runs it safely.

Typing must never act outside the editor or tie up the console. Only an explicit
list of syntax runs. A trace function stops Python code that takes too long, but
it cannot stop a native call, so anything that could make one single native
operation long is refused or bounded here.
"""

import ast
import builtins
import sys
import time

from .api import Anchor

TIME_LIMIT = 0.1
MAX_RANGE = 100_000
MAX_NUMBER = 1e15
MAX_STRING = 1_000

METHODS = {
    "find",
    "pick",
    "move",
    "delete",
    "place",
    "select",
    "key",
    "clear_key",
    "always",
    "born_here",
    "stagger_births",
    "tag",
    "line",
    "lines",
    "group",
    "ungroup",
    "add",
    "move_child",
    "add_item",
    "remove",
    "align",
    "distribute_h",
    "distribute_v",
    "center_on_slide",
    "arrange_grid",
    "duplicate",
    "copy",
    "cut",
    "copy_to",
    "send_forward",
    "send_backward",
    "send_to_front",
    "send_to_back",
}
# `Image` is left out: decoding a file is one long native call that cannot be stopped.
# `Drawing` and `edit` are left out because they act outside the editor.
CONSTRUCTORS = {
    "Rect", "Ellipse", "Line", "Text", "Code", "Group", "Row", "Column", "Col", "grid", "cue",
    "paste",
}
SETTABLE = {
    "index",
    "x",
    "y",
    "w",
    "h",
    "x2",
    "y2",
    "fill",
    "stroke",
    "corner_radius",
    "name",
    "markup",
    "source",
    "language",
    "theme",
    "font",
    "size",
    "scale",
    "rotation",
    "opacity",
    "direction",
    "align",
    "gap",
    "reserve",
    "born",
    "dies",
    "center",
    "left",
    "right",
    "top",
    "bottom",
    "top_left",
    "top_right",
    "bottom_left",
    "bottom_right",
}
PURE_BUILTINS = {"len", "min", "max", "abs", "sum", "sorted", "any", "all", "range", "print"}
GUARD_NAMES = {ast.Add: "_guard_add", ast.Mult: "_guard_mul", ast.Mod: "_guard_mod"}

ALLOWED_NODES = (
    ast.Module,
    ast.Expr,
    ast.Assign,
    ast.For,
    ast.If,
    ast.Name,
    ast.Load,
    ast.Store,
    ast.Constant,
    ast.Attribute,
    ast.Call,
    ast.keyword,
    ast.Compare,
    ast.BoolOp,
    ast.UnaryOp,
    ast.BinOp,
    ast.IfExp,
    ast.Lambda,
    ast.arguments,
    ast.arg,
    ast.List,
    ast.Tuple,
    ast.ListComp,
    ast.GeneratorExp,
    ast.comprehension,
    ast.Subscript,
    ast.Slice,
    ast.operator,
    ast.unaryop,
    ast.cmpop,
    ast.boolop,
)

REFUSED_OPERATORS = (ast.Pow, ast.LShift, ast.RShift, ast.MatMult, ast.BitOr, ast.BitAnd, ast.BitXor)


class NotPreviewable(Exception):
    pass


class PreviewTimeout(Exception):
    pass


def _local_names(tree: ast.AST) -> set[str]:
    names = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Name) and isinstance(node.ctx, ast.Store):
            names.add(node.id)
        elif isinstance(node, ast.arg):
            names.add(node.arg)
    return names


def _check(tree: ast.AST, allowed: set[str]) -> None:
    usable = allowed | _local_names(tree) | PURE_BUILTINS
    for node in ast.walk(tree):
        if not isinstance(node, ALLOWED_NODES) or isinstance(node, REFUSED_OPERATORS):
            raise NotPreviewable(type(node).__name__)
        if isinstance(node, ast.Name) and node.id not in usable:
            raise NotPreviewable(node.id)
        if isinstance(node, ast.Attribute):
            if node.attr.startswith("_"):
                raise NotPreviewable(node.attr)
            if isinstance(node.ctx, ast.Store) and node.attr not in SETTABLE:
                raise NotPreviewable(node.attr)
        if isinstance(node, ast.Subscript) and isinstance(node.ctx, ast.Store):
            raise NotPreviewable("item assignment")
        if isinstance(node, ast.Constant):
            value = node.value
            if isinstance(value, (int, float)) and abs(value) > MAX_NUMBER:
                raise NotPreviewable("large number")
            if isinstance(value, (str, bytes)) and len(value) > MAX_STRING:
                raise NotPreviewable("long string")
        if isinstance(node, ast.Call):
            callee = node.func
            if isinstance(callee, ast.Name):
                if callee.id not in CONSTRUCTORS and callee.id not in PURE_BUILTINS:
                    raise NotPreviewable(callee.id)
            elif not (isinstance(callee, ast.Attribute) and callee.attr in METHODS):
                raise NotPreviewable("call")


class _Guards(ast.NodeTransformer):
    """Sends arithmetic that could build huge values through checked functions."""

    def visit_BinOp(self, node: ast.BinOp) -> ast.AST:
        self.generic_visit(node)
        name = GUARD_NAMES.get(type(node.op))
        if name is None:
            return node
        call = ast.Call(ast.Name(name, ast.Load()), [node.left, node.right], [])
        return ast.copy_location(call, node)


def _numeric(value) -> None:
    if not isinstance(value, (int, float)):
        raise NotPreviewable("arithmetic on something other than numbers")


def _bounded(result):
    if abs(result) > MAX_NUMBER:
        raise NotPreviewable("large result")
    return result


def _guard_add(a, b):
    if isinstance(a, Anchor) and isinstance(b, tuple) and len(b) == 2:
        _numeric(b[0]), _numeric(b[1])
        return a + b
    _numeric(a), _numeric(b)
    return _bounded(a + b)


def _guard_mul(a, b):
    _numeric(a), _numeric(b)
    return _bounded(a * b)


def _guard_mod(a, b):
    _numeric(a), _numeric(b)
    return _bounded(a % b)


def _range(*arguments):
    result = range(*arguments)
    if len(result) > MAX_RANGE:
        raise NotPreviewable("large range")
    return result


def _environment(bound: dict, printed: list) -> dict:
    allowed = {name: getattr(builtins, name) for name in PURE_BUILTINS - {"range", "print"}}
    allowed["range"] = _range
    allowed["print"] = lambda *values, **_options: printed.extend(values)
    return {
        **bound,
        "__builtins__": allowed,
        "_guard_add": _guard_add,
        "_guard_mul": _guard_mul,
        "_guard_mod": _guard_mod,
    }


def evaluate(text: str, bound: dict):
    """Runs `text` if it is allowed. Returns what it printed and its final value."""
    tree = ast.parse(text, "<preview>", "exec")
    _check(tree, set(bound))
    tree = ast.fix_missing_locations(_Guards().visit(tree))

    final = None
    if tree.body and isinstance(tree.body[-1], ast.Expr):
        final = ast.Expression(tree.body.pop().value)
    printed: list = []
    environment = _environment(bound, printed)
    body = compile(tree, "<preview>", "exec")
    expression = compile(final, "<preview>", "eval") if final else None

    deadline = time.monotonic() + TIME_LIMIT

    def trace(_frame, _event, _arg):
        if time.monotonic() > deadline:
            raise PreviewTimeout
        return trace

    sys.settrace(trace)
    try:
        exec(body, environment)
        if expression:
            printed.append(eval(expression, environment))
        return printed
    finally:
        sys.settrace(None)
