"""Whatever is saved, the registrations match the files on disk, or the last load that worked
(feature 029, SC-004)."""

import random

import pytest
from code_support import Project, reset
from fairyflow.console import components, functions

FILES = ("prologue.py", "shapes.py", "parts/waves.py")
EDITS = 20


@pytest.fixture
def project(tmp_path):
    found = Project(tmp_path / "talk")
    yield found
    reset()


def source(path: str, names: dict[str, int], broken: str | None) -> str:
    """A file that defines a function and a generator per name, each answering with its value."""
    lines = ["import fairyflow as ff"]
    if path == "prologue.py":
        lines += ["import shapes", "from parts import waves"]
    for name, value in names.items():
        lines += [
            "@ff.function",
            f"def f_{name}():",
            f"    return {value}",
            "@ff.component",
            f"def g_{name}(c, n: float = {value}):",
            "    pass",
        ]
    # A failure comes last, after the file has registered what it defines.
    if broken == "syntax":
        lines.append("def broken(:")
    elif broken == "raise":
        lines.append("raise RuntimeError('broken')")
    return "\n".join(lines) + "\n"


def registered() -> dict[str, tuple[int, float]]:
    """`name -> (the function's result, the generator's default)`, for every name."""
    found = {}
    for name in functions.REGISTRY.names():
        short = name.removeprefix("f_")
        generator = components.REGISTRY.get(f"g_{short}")
        found[short] = (functions.REGISTRY.get(name)(), generator.params[0].default)
    assert sorted(components.REGISTRY.names()) == sorted(f"g_{n}" for n in found)
    return found


@pytest.mark.parametrize("seed", [1, 7, 29, 2027])
def test_registrations_follow_the_files(project, seed):
    chance = random.Random(seed)
    names = {path: {} for path in FILES}
    broken: dict[str, str | None] = {path: None for path in FILES}
    for index, path in enumerate(FILES):
        names[path][f"first{index}"] = index
        project.write(path, source(path, names[path], None))
    project.ok()
    expected = {n: (v, v) for found in names.values() for n, v in found.items()}
    assert registered() == expected

    for step in range(EDITS):
        path = chance.choice(FILES)
        edit = chance.choice(["change", "add", "remove", "syntax", "raise", "mend"])
        if edit == "add":
            names[path][f"n{step}"] = step
        elif edit == "remove" and names[path]:
            del names[path][chance.choice(sorted(names[path]))]
        elif edit == "change" and names[path]:
            names[path][chance.choice(sorted(names[path]))] = 100 + step
        elif edit in ("syntax", "raise"):
            broken[path] = edit
        if edit not in ("syntax", "raise"):
            broken[path] = None
        project.write(path, source(path, names[path], broken[path]))
        result = project.load()
        where = f"seed {seed}, step {step}: {edit} {path}"
        if any(broken.values()):
            assert result["error"] is not None, where
        else:
            assert result["error"] is None, f"{where}: {result['error']}"
            expected = {n: (v, v) for found in names.values() for n, v in found.items()}
        assert registered() == expected, where
