"""Project code runs as real modules with required imports, through a staged load (feature 029)."""

import sys

import pytest
from code_support import READ_ONLY, Project, modules_under, reset
from fairyflow.console import components, functions

PROLOGUE = """
import fairyflow as ff
from helper import SIZE

@ff.function
def wave(t):
    return t * SIZE

@ff.component
def badge(c, label: str = "new"):
    pass
"""


@pytest.fixture
def project(tmp_path):
    found = Project(tmp_path / "talk")
    yield found
    reset()


def registered():
    return sorted(functions.REGISTRY.names()), sorted(components.REGISTRY.names())


def state(project):
    """What a failed load must leave as it was."""
    # The console's own names are made anew for each command.
    names = {
        k: v
        for k, v in project.runtime.namespace.items()
        if not k.startswith("__") and k not in project.runtime.bound
    }
    return (
        {n: functions.REGISTRY.get(n) for n in functions.REGISTRY.names()},
        {n: components.REGISTRY.get(n) for n in components.REGISTRY.names()},
        {n: components.REGISTRY.generation(n) for n in components.REGISTRY.names()},
        names,
        {n: sys.modules[n] for n in modules_under(project.root)},
    )


def test_a_load_registers_functions_and_generators(project):
    project.write("helper.py", "SIZE = 3\n")
    project.write("prologue.py", PROLOGUE)
    changed = []
    components.REGISTRY.on_change = changed.append
    try:
        project.ok()
    finally:
        components.REGISTRY.on_change = None
    assert registered() == (["wave"], ["badge"])
    assert changed == ["badge"]
    assert components.REGISTRY.origins() == {"badge": "prologue"}
    assert functions.REGISTRY.get("wave")(2) == 6
    assert project.value("wave(4)") == 12
    assert not project.doc.read_only


@pytest.mark.parametrize(
    ("added", "words"),
    [
        ("def broken(:\n", "SyntaxError"),
        ("raise RuntimeError('halfway')\n", "RuntimeError: halfway"),
        ("from fairyflow import project\nproject.background = 'red'\n", READ_ONLY),
        ("import fairyflow as ff\n@ff.function\ndef sin(x):\n    return x\n", "built-in"),
    ],
)
def test_a_failed_load_changes_nothing(project, added, words):
    project.write("helper.py", "SIZE = 3\n")
    project.write("prologue.py", PROLOGUE)
    project.ok()
    project.run("mine = 5")
    before = state(project)
    changed = []
    functions.REGISTRY.on_change = components.REGISTRY.on_change = changed.append
    try:
        project.write("helper.py", "SIZE = 4\n")
        project.write("extra.py", "")
        project.write(
            "prologue.py",
            "import fairyflow as ff\nimport extra\nfrom helper import SIZE\n"
            "@ff.function\ndef added(t):\n    return t\n" + added,
        )
        result = project.load()
    finally:
        functions.REGISTRY.on_change = components.REGISTRY.on_change = None
    assert words in result["error"]
    assert state(project) == before
    assert changed == []
    assert not project.doc.read_only


def test_project_modules_are_fresh_on_every_load_and_installed_ones_are_not(project):
    project.write("components/stack.py", "from values import GAP\n")
    project.write("values.py", "GAP = 1\n")
    project.write("prologue.py", "import colorsys\nfrom components.stack import GAP\n")
    project.ok()
    installed = sys.modules["colorsys"]
    assert project.value("GAP") == 1
    # The same size and, most likely, the same second as before: no cache may answer for it.
    project.write("values.py", "GAP = 2\n")
    project.ok()
    assert project.value("GAP") == 2
    assert sys.modules["colorsys"] is installed
    assert not list(project.root.rglob("__pycache__")), "nothing is written into the project"


@pytest.mark.parametrize("folder", ["parts", "parts/deep/down"])
def test_a_module_that_is_a_submodule_of_a_folder_is_fresh_too(project, folder):
    package = folder.replace("/", ".")
    project.write(f"{folder}/one.py", "N = 1\n")
    project.write("prologue.py", f"from {package} import one\nN = one.N\n")
    project.ok()
    project.write(f"{folder}/one.py", "N = 2\n")
    project.ok()
    assert project.value("N") == 2


def test_a_module_two_imports_deep_is_fresh_for_every_module_that_imports_it(project):
    project.write("components/__init__.py", "")
    project.write("components/values.py", "GAP = 1\n")
    project.write("components/stack.py", "from components.values import GAP\n")
    project.write("sizes.py", "from components import values\n")
    project.write(
        "prologue.py", "import sizes\nfrom components.stack import GAP\nOTHER = sizes.values.GAP\n"
    )
    project.ok()
    project.write("components/values.py", "GAP = 2\n")
    project.ok()
    assert project.value("(GAP, OTHER)") == (2, 2)


def test_the_project_folder_is_first_on_the_path(project):
    project.write("prologue.py", "")
    project.ok()
    assert sys.path[0] == str(project.root.resolve())


def test_console_names_survive_a_load(project):
    project.write("prologue.py", "SHARED = 'prologue'\n")
    project.run("mine = 5")
    project.run("SHARED = 'console'")
    project.ok()
    project.ok()
    assert project.value("(mine, SHARED)") == (5, "console")


def test_the_prologues_public_names_reach_the_console(project):
    project.write(
        "prologue.py",
        "import fairyflow as ff\nfrom fairyflow import Rect, scene\n"
        "GAP = 8\n_hidden = 1\n"
        "def helper():\n    return GAP\n"
        "def other():\n    pass\n",
    )
    console_rect = project.value("Rect")
    project.ok()
    names = project.runtime.namespace
    assert project.value("helper()") == 8
    assert "_hidden" not in names
    assert names["ff"] is not sys.modules["fairyflow"]
    assert type(project.value("Rect")) is type(console_rect), "the console keeps its own name"
    assert type(names["scene"]).__name__ == "SceneRef"

    project.run("other = 'mine now'")
    project.write("prologue.py", "GAP = 9\n")
    project.ok()
    assert "helper" not in names, "a name gone from the prologue is gone"
    assert names["other"] == "mine now"
    assert names["GAP"] == 9


def test_a_console_name_must_be_imported(project):
    project.write("prologue.py", "box = Rect(w=1, h=1)\n")
    error = project.load()["error"]
    assert error.splitlines()[-1] == (
        "NameError: name 'Rect' is not defined. Add: from fairyflow import Rect"
    )


def test_an_imported_name_follows_the_current_scene(project):
    project.write("prologue.py", "from fairyflow import scene\ndef where():\n    return scene._id\n")
    project.ok()
    assert project.value("where()") == "scene1"
    project.doc.scene = "scene2"
    assert project.value("where()") == "scene2"


@pytest.mark.parametrize("name", ["scene", "project"])
def test_imported_names_refuse_inside_a_generator(project, name):
    use = "scene.elements" if name == "scene" else "project.resolution"
    project.write(
        "prologue.py",
        f"import fairyflow as ff\nfrom fairyflow import {name}\n"
        "@ff.component\ndef peek(c):\n"
        f"    print({use if name == 'project' else 'slide_or_scene()'})\n"
        "def slide_or_scene():\n    from fairyflow import project\n    return project.resolution\n",
    )
    project.ok()
    result = project.runtime.generate("peek", {}, 10, 10, project.doc)
    assert "a generator cannot read the project" in result["error"]


def test_a_deleted_prologue_removes_what_it_registered(project):
    project.write("helper.py", "SIZE = 3\n")
    project.write("prologue.py", PROLOGUE)
    project.ok()
    project.run("@ff.function\ndef typed(t):\n    return t")
    (project.root / "prologue.py").unlink()
    result = project.ok()
    assert result["no_code"]
    assert registered() == (["typed"], [])
    assert "wave" not in project.runtime.namespace


def test_an_error_in_a_module_names_both_files(project):
    project.write("components/stack.py", "import fairyflow as ff\n\ngap = 10 +\n")
    project.write("prologue.py", "import fairyflow as ff\n\nfrom components.stack import stack\n")
    result = project.load()
    assert result["locations"] == [("prologue.py", 3), ("components/stack.py", 3)]
    text = result["error"]
    assert 'File "prologue.py", line 3' in text
    assert 'File "components/stack.py", line 3' in text
    assert str(project.root) not in text and "importlib" not in text and "loader.py" not in text
    assert text.splitlines()[-1].startswith("SyntaxError")

    project.write("components/stack.py", "def stack():\n    pass\n")
    project.write("prologue.py", "from components.stack import missing\n")
    error = project.load()["error"]
    assert "missing" in error and "components.stack" in error
    assert 'File "prologue.py", line 1' in error


def test_a_project_file_that_hides_an_installed_module_wins_and_warns_once(project):
    import colorsys

    project.write("colorsys.py", "MINE = True\n")
    project.write("components/json.py", "")
    project.write("prologue.py", "import colorsys\nimport colorsys as again\nM = colorsys.MINE\n")
    result = project.ok()
    assert project.value("M") is True
    assert result["warnings"] == [
        'colorsys.py hides the installed module "colorsys" for this project\'s code'
    ]
    assert sys.modules["colorsys"] is colorsys, "the editor keeps the installed one"
    assert project.ok()["warnings"] == result["warnings"]


def test_a_linked_file_outside_the_project_is_not_reloaded(project, tmp_path):
    outside = tmp_path / "shared"
    outside.mkdir()
    (outside / "far_away.py").write_text("N = 1\n")
    project.write("prologue.py", "import far_away\nN = far_away.N\n")
    (project.root / "far_away.py").symlink_to(outside / "far_away.py")
    try:
        project.ok()
        first = sys.modules["far_away"]
        (outside / "far_away.py").write_text("N = 22\n")
        project.ok()
        assert sys.modules["far_away"] is first
    finally:
        sys.modules.pop("far_away", None)


def test_reload_prologue_loads_through_the_same_path(project):
    project.write("prologue.py", "A = 1\n")
    result = project.run("reload_prologue()")
    assert result["status"] == "ok"
    assert result["code_load"] == {"trusted": True, "error": None, "locations": []}
    assert project.value("A") == 1

    project.write("prologue.py", "print('before')\nraise ValueError('no')\n")
    result = project.run("reload_prologue()")
    assert result["status"] == "error"
    assert "ValueError: no" in result["error"]
    assert result["locations"] == [("prologue.py", 2)]
    assert result["output"] == "before\n"
    assert result["code_load"]["error"] == result["error"]
    assert project.value("A") == 1
    assert project.run("1 + 1").get("code_load") is None


def test_reload_prologue_cannot_run_while_code_loads(project):
    project.write("prologue.py", "from fairyflow import reload_prologue\nreload_prologue()\n")
    assert "while project code loads" in project.load()["error"]


def test_every_console_name_can_be_imported(project):
    from fairyflow.console import api

    project.write("prologue.py", "")
    project.ok()
    project.run("pass")
    assert set(project.runtime.bound) == set(api.project._CONSOLE_NAMES)
    names = ", ".join(sorted(api.project._CONSOLE_NAMES - {"ff"}))
    project.write("prologue.py", f"from fairyflow import {names}, component, function, range, Color\n")
    project.ok()


def test_proxies_pass_for_the_objects_they_stand_for(project):
    """The console API's type checks accept an imported `scene`, `sel`, `slide` or class."""
    import fairyflow as ff
    from fairyflow.console import api

    project.write("prologue.py", "")
    project.ok()
    project.run("pass")
    bound = project.runtime.bound
    for name, kind in (
        ("scene", api.SceneRef),
        ("sel", api.Collection),
        ("slide", api.Slide),
        ("project", api.Project),
    ):
        proxy = getattr(ff, name)
        assert isinstance(proxy, kind), name
        assert api._unwrap(proxy) is bound[name], name
    assert isinstance(bound["sel"], ff.Collection)
    assert api._unwrap(ff.fill) is bound["fill"]
    assert str(ff.fill) == "fill"
    assert str(ff.fill - 10) == "fill - 10" and str(10 - ff.fill) == "10 - fill"
    assert ff.scene == bound["scene"] and bound["scene"] == ff.scene
    assert len(ff.sel) == 0 and list(ff.sel) == []
    assert ff.slide.ref.w._text == "slide.w"


def test_outside_the_editor_an_imported_name_says_so():
    import fairyflow as ff

    reset()
    with pytest.raises(RuntimeError, match="only inside the editor"):
        ff.scene.elements
    with pytest.raises(AttributeError):
        ff.nothing_of_the_kind


def test_generators_say_where_they_are_defined_and_errors_where_they_failed(project):
    import json

    project.write(
        "parts/stack.py",
        "import fairyflow as ff\n\n@ff.component\ndef stack(c, n: int = 1):\n    check(n)\n\n"
        "def check(n):\n    raise ValueError('too big')\n",
    )
    project.write(
        "prologue.py",
        "import fairyflow as ff\nfrom parts.stack import stack\n"
        "@ff.function\ndef wave(t):\n    raise ValueError('no wave')\n",
    )
    project.ok()
    copied = json.loads(components.REGISTRY.signature_json("stack"))
    assert copied["source"] == {"file": "parts/stack.py", "line": 4}
    assert [p["name"] for p in copied["params"]] == ["n"]

    failed = project.runtime.generate("stack", {}, 10, 10, project.doc)
    assert (failed["file"], failed["line"]) == ("parts/stack.py", 8)
    assert 'File "parts/stack.py", line 5' in failed["error"]

    with pytest.raises(ValueError) as raised:
        functions.REGISTRY.invoke(functions.REGISTRY.get("wave"), (1,))
    assert raised.value._fairyflow_location == ("prologue.py", 5)

    project.run("@ff.component\ndef typed(c):\n    raise ValueError('typed')")
    assert "source" not in json.loads(components.REGISTRY.signature_json("typed"))
    failed = project.runtime.generate("typed", {}, 10, 10, project.doc)
    assert "file" not in failed and "ValueError: typed" in failed["error"]


def test_a_traceback_shows_none_of_the_editors_frames(project):
    project.write("prologue.py", "from fairyflow import expr\nexpr(text=1, more=2)\n")
    result = project.load()
    assert result["locations"] == [("prologue.py", 2)]
    frames = [line for line in result["error"].splitlines() if line.startswith('  File "')]
    assert frames == ['  File "prologue.py", line 2, in <module>'], result["error"]
