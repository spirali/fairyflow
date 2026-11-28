"""The type information outside code editors read matches the console's real names
(feature 029, FR-024)."""

import ast
import builtins
import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STUB = ROOT / "python/fairyflow/__init__.pyi"
REGENERATE = "run `uv run python scripts/gen_stubs.py` and commit the result"


def generator():
    spec = importlib.util.spec_from_file_location("gen_stubs", ROOT / "scripts/gen_stubs.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def top_level(tree: ast.Module) -> dict[str, ast.AST]:
    found = {}
    for node in tree.body:
        if isinstance(node, (ast.FunctionDef, ast.ClassDef)):
            found[node.name] = node
        elif isinstance(node, ast.AnnAssign):
            found[node.target.id] = node
    return found


def test_the_committed_stub_is_what_the_console_offers():
    assert generator().generate() == STUB.read_text(), f"{STUB.name} is out of date: {REGENERATE}"


def test_every_importable_name_is_declared():
    import fairyflow as ff
    from fairyflow.console.api.project import _CONSOLE_NAMES
    from fairyflow.console.expr import ff as namespace

    declared = top_level(ast.parse(STUB.read_text()))
    members = {n for n in dir(namespace) if not n.startswith("_") and n != "BUILTIN_FUNCTIONS"}
    missing = (set(_CONSOLE_NAMES) - {"ff"} | members) - set(declared)
    assert not missing
    assert ff.GenContext.__name__ == "GenContext"


def test_a_constructor_lists_its_real_parameters_with_their_documentation():
    declared = top_level(ast.parse(STUB.read_text()))
    rect = declared["Rect"]
    names = [a.arg for a in rect.args.args]
    assert names[:4] == ["x", "y", "w", "h"] and "corner_radius" in names
    assert rect.args.kwarg is None, "a misspelled parameter must be reported"
    assert "Creates a rectangle" in ast.get_docstring(rect)
    context = {n.name for n in declared["GenContext"].body if isinstance(n, ast.FunctionDef)}
    assert {"w", "h", "add", "port", "measure"} <= context


def test_every_name_an_annotation_uses_is_declared():
    tree = ast.parse(STUB.read_text())
    known = set(top_level(tree)) | set(dir(builtins)) | {"_F"}
    for node in tree.body:
        if isinstance(node, (ast.Import, ast.ImportFrom)):
            known |= {alias.asname or alias.name for alias in node.names}
    annotations = []
    for node in ast.walk(tree):
        if isinstance(node, ast.arg) and node.annotation:
            annotations.append(node.annotation)
        elif isinstance(node, ast.FunctionDef) and node.returns:
            annotations.append(node.returns)
        elif isinstance(node, ast.AnnAssign):
            annotations.append(node.annotation)
    assert annotations
    unknown = {
        name.id
        for annotation in annotations
        for name in ast.walk(annotation)
        if isinstance(name, ast.Name) and name.id not in known
    }
    assert not unknown
