"""Feature 014: `export_package()`, `export_pdf()` and `fairyflow play`."""

import json
import re
import shutil
import subprocess
import sys
import time
import zipfile
from pathlib import Path

import pytest
from conftest import ConsoleClient, start_editor, stop_editor, wait_saved

FIXTURES = Path(__file__).parent.parent / "fixtures"
LOGO = "../export_talk_shared/logo.svg"

errors = ConsoleClient.error_texts


def copy_fixture(tmp_path: Path, name: str) -> Path:
    for folder in (name, "export_talk_shared", "fonts"):
        shutil.copytree(FIXTURES / folder, tmp_path / folder, dirs_exist_ok=True)
    return tmp_path / name


def wait_idle(console, timeout=10):
    deadline = time.monotonic() + timeout
    while True:
        message = console._next(deadline - time.monotonic())
        if message and message["type"] == "console_state" and message["state"] == "idle":
            return


class Opened:
    """An editor on a copy of a fixture project, with its console."""

    def __init__(self, tmp_path: Path, name: str, trust: bool | None = None, prepare=None):
        self.root = copy_fixture(tmp_path, name)
        if prepare:
            prepare(self.root)
        self.editor = start_editor(self.root, tmp_path / "data")
        self.console = ConsoleClient(self.editor)
        if trust is not None:
            self.console.wait_for("trust_question")
            self.console.send(type="trust_answer", trust=trust)
            if trust:
                wait_idle(self.console)

    def close(self):
        self.console.close()
        stop_editor(self.editor)


@pytest.fixture
def opened(tmp_path):
    made = []

    def open_fixture(name="export_talk", trust=None, prepare=None) -> Opened:
        made.append(Opened(tmp_path, name, trust, prepare))
        return made[-1]

    yield open_fixture
    for project in made:
        project.close()


def output(lines) -> list[str]:
    return "\n".join(line["text"] for line in lines if line["kind"] == "output").splitlines()


def manifest(path: Path) -> dict:
    with zipfile.ZipFile(path) as package:
        return json.loads(package.read("package.json"))


def scene_file(path: Path, name: str) -> dict:
    with zipfile.ZipFile(path) as package:
        listed = next(s for s in manifest(path)["scenes"] if s["name"] == name)
        return json.loads(package.read(listed["file"]))


def element(scene: dict, name: str) -> dict:
    return next(e for e in scene["elements"] if e.get("name") == name)


def test_the_default_target_is_in_the_export_folder(opened):
    project = opened()
    target = project.root / "export" / "export_talk.ff2pkg"
    lines = project.console.ok("path = export_package()")
    size = f"{target.stat().st_size / 1e6:.1f} MB"
    assert output(lines) == [f"exported 3 scenes, 9 stops to {target} ({size})"]
    assert project.console.value("path") == repr(str(target))
    assert [s["name"] for s in manifest(target)["scenes"]] == ["intro", "code", "outro"]


def test_a_relative_path_is_in_the_project_and_gets_the_extension(opened):
    project = opened()
    project.console.ok("written = export_package('talk')")
    assert project.console.value("written") == repr(str(project.root / "talk.ff2pkg"))
    assert (project.root / "talk.ff2pkg").is_file()
    project.console.ok("import pathlib; export_package(pathlib.Path('other.ff2pkg'))")
    assert (project.root / "other.ff2pkg").is_file()


def test_a_path_of_the_wrong_type_is_refused(opened):
    project = opened()
    assert errors(project.console.run("export_package(3)")) == [
        'TypeError: export_package: path must be a path such as "talk.ff2pkg", got 3 (int)'
    ]
    assert not (project.root / "export").exists()


def test_a_missing_image_lists_it_with_no_traceback(opened):
    project = opened()
    logo = project.root / LOGO
    logo.rename(logo.with_suffix(".away"))
    assert errors(project.console.run("export_package()")) == [
        "ExportError: export_package: 1 missing item, nothing was written:\n"
        f'  image "{LOGO}": not found (scenes: outro)'
    ]
    assert not (project.root / "export").exists()
    # The error can be caught by name.
    project.console.ok(
        "try:\n    export_package()\nexcept ExportError:\n    caught = True\n"
    )
    assert project.console.value("caught") == "True"


def test_python_functions_are_baked_into_the_package(opened):
    project = opened("export_extras", trust=True)
    lines = project.console.ok("export_package()")
    report = output(lines)[0]
    assert report.startswith("exported 2 scenes, 5 stops to ")
    assert report.endswith(" function calls baked"), report
    target = project.root / "export" / "export_extras.ff2pkg"
    assert manifest(target)["scenes"][0]["baked"] == "baked/waves.json"
    with zipfile.ZipFile(target) as package:
        baked = json.loads(package.read("baked/waves.json"))
    assert baked["generations"] == {"wave": 0}


def raising_wave(root: Path) -> None:
    prologue = root / "prologue.py"
    good = "    return math.sin(phase * n) * 100\n"
    text = prologue.read_text()
    assert good in text
    bad = "    if phase > 2:\n        raise ValueError('phase out of range')\n"
    prologue.write_text(text.replace(good, bad + good))


def test_a_function_that_raises_stops_the_export(opened):
    project = opened("export_extras", trust=True, prepare=raising_wave)
    text = errors(project.console.run("export_package()"))[0]
    first, second = text.splitlines()[:2]
    assert first.startswith("ExportError: export_package: "), text
    assert first.endswith(", nothing was written:"), text
    source = (project.root / "prologue.py").read_text().splitlines()
    line = next(n for n, text in enumerate(source, 1) if "raise ValueError" in text)
    assert second == (
        '  scene "waves" at 0.967 s: g.dot.y: wave() raised ValueError: phase out of range'
        f" (prologue.py:{line})"
    )
    assert "Traceback" not in text
    assert not (project.root / "export").exists()


def test_an_untrusted_prologue_means_its_functions_are_missing(opened):
    project = opened("export_extras", trust=False)
    assert errors(project.console.run("export_package()")) == [
        "ExportError: export_package: 1 problem, nothing was written:\n"
        '  scene "waves": wave() is not registered (used by g.dot.y)'
    ]


def test_a_function_registered_from_the_console_is_baked(opened):
    project = opened("export_extras", trust=False)
    project.console.ok("@ff.function\ndef wave(phase, n):\n    return phase + n\n")
    report = output(project.console.ok("export_package()"))[0]
    assert report.endswith(" function calls baked"), report


def test_constant_inputs_run_a_function_once(opened):
    project = opened("export_extras", trust=False)
    project.console.ok(
        "ran = []\n@ff.function\ndef wave(phase, n):\n    ran.append(phase)\n    return 5\n"
    )
    # A binding whose inputs stay the same for the whole scene.
    waves = project.root / "scenes" / "waves.json"
    waves.write_text(waves.read_text().replace("wave(phase, 3)", "wave(0.5, 3)"))
    wait_saved()
    time.sleep(0.5)
    report = output(project.console.ok("export_package()"))[0]
    # The canvas evaluated the scene before the file changed. With the new inputs the function
    # ran once in all: whether the canvas or the export asked first, the other used the result.
    assert project.console.value("ran.count(0.5)") == "1", project.console.value("ran")
    assert report.endswith(" function calls baked"), report


def test_export_makes_no_undo_step(opened):
    project = opened()
    project.console.ok("r = Rect(x=1, y=1, w=5, h=5, name='added')")
    project.console.ok("export_package()")
    project.console.ok("undo()")
    assert project.console.value("'added' in [e.name for e in scene.elements]") == "False"


def test_a_command_that_edits_and_exports_exports_the_edit(opened):
    project = opened()
    before = project.console.value("scene.elements[0].x")
    project.console.ok("scene.elements[0].x = 640; export_package()")
    target = project.root / "export" / "export_talk.ff2pkg"
    exported = element(scene_file(target, "intro"), "title")
    assert 640 in [exported["x"], *(k["v"] for k in exported["tracks"].get("x", []))]
    project.console.ok("undo()")
    assert project.console.value("scene.elements[0].x") == before


def test_typing_an_export_does_not_run_it(opened):
    project = opened()
    project.console.send(type="console_preview", text="export_package()")
    project.console.wait_for("console_preview")
    assert not (project.root / "export").exists()


def test_an_interrupted_export_writes_nothing(opened):
    project = opened("export_extras", trust=False)
    project.console.ok(
        "import time\n@ff.function\ndef wave(phase, n):\n    time.sleep(0.1)\n    return phase\n"
    )
    project.console.send(type="console_run", text="export_package()")
    deadline = time.monotonic() + 5
    while True:
        message = project.console._next(deadline - time.monotonic())
        if message and message["type"] == "console_state" and message["state"] == "running":
            break
    time.sleep(0.5)
    start = time.monotonic()
    project.console.send(type="console_interrupt")
    wait_idle(project.console, 5)
    assert time.monotonic() - start < 2
    assert not (project.root / "export").exists()
    assert project.console.value("1 + 1") == "2"


# ---- export_pdf ------------------------------------------------------------


def pdf_pages(path: Path) -> int:
    data = path.read_bytes()
    assert data.startswith(b"%PDF-")
    return len(re.findall(rb"/Type\s*/Page(?![a-zA-Z])", data))


def test_the_pdf_has_a_page_for_each_stop(opened):
    project = opened()
    target = project.root / "export" / "export_talk.pdf"
    lines = project.console.ok("path = export_pdf()")
    size = f"{target.stat().st_size / 1e6:.1f} MB"
    assert output(lines) == [f"exported 9 pages to {target} ({size})"]
    assert project.console.value("path") == repr(str(target))
    assert pdf_pages(target) == 9


def test_the_pdf_path_is_relative_to_the_project_and_gets_the_extension(opened):
    project = opened()
    project.console.ok("written = export_pdf('handout')")
    assert project.console.value("written") == repr(str(project.root / "handout.pdf"))
    project.console.ok(f"export_pdf({str(project.root / 'full.pdf')!r})")
    assert (project.root / "full.pdf").is_file()
    assert errors(project.console.run("export_pdf(3)")) == [
        'TypeError: export_pdf: path must be a path such as "talk.pdf", got 3 (int)'
    ]


def test_a_pdf_with_something_missing_is_not_written(opened):
    project = opened()
    logo = project.root / LOGO
    logo.rename(logo.with_suffix(".away"))
    assert errors(project.console.run("export_pdf()")) == [
        "ExportError: export_pdf: 1 missing item, nothing was written:\n"
        f'  image "{LOGO}": not found (scenes: outro)'
    ]
    assert not (project.root / "export").exists()


def test_a_function_that_raises_stops_the_pdf(opened):
    project = opened("export_extras", trust=True, prepare=raising_wave)
    text = errors(project.console.run("export_pdf()"))[0]
    assert text.startswith("ExportError: export_pdf: "), text
    assert "g.dot.y: wave() raised ValueError: phase out of range" in text
    assert not (project.root / "export").exists()


def test_a_pdf_bakes_functions_and_makes_no_undo_step(opened):
    project = opened("export_extras", trust=True)
    project.console.ok("r = Rect(x=1, y=1, w=5, h=5, name='added')")
    report = output(project.console.ok("export_pdf()"))[0]
    assert report.startswith("exported 5 pages to "), report
    assert report.endswith(" function calls baked"), report
    project.console.ok("undo()")
    assert project.console.value("'added' in [e.name for e in scene.elements]") == "False"


# ---- fairyflow play ----------------------------------------------------------


def fairyflow_play(*arguments) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, "-m", "fairyflow", "play", *map(str, arguments)],
        capture_output=True,
        text=True,
        timeout=30,
    )


def test_fairyflow_play_reports_bad_arguments_and_opens_no_window(opened):
    project = opened()
    project.console.ok("export_package()")
    package = project.root / "export" / "export_talk.ff2pkg"
    for scene in (9, 0, -1):
        result = fairyflow_play(package, "--scene", scene)
        assert result.returncode == 2, result.stderr
        assert result.stderr.strip() == f"fairyflow: --scene must be 1 to 3, got {scene}"
    missing = project.root / "no.ff2pkg"
    result = fairyflow_play(missing)
    assert result.returncode == 2
    assert result.stderr.startswith(f"fairyflow: cannot open {missing}: ")
    result = fairyflow_play(project.root / "project.toml", "--twin")
    assert result.returncode == 2
    assert result.stderr.strip() == f"fairyflow: {project.root / 'project.toml'} is not a valid package"


def test_a_stale_component_is_exported_as_stored_with_a_warning(tmp_path):
    """Feature 014, FR-035: the author declined the update, so the stored children go into the
    package, and the report says so."""
    project, data = tmp_path / "talk", tmp_path / "data"
    source = (
        "import fairyflow as ff\nfrom fairyflow import Rect\n"
        "@ff.component\n"
        "def block(c, n: float = 2):\n"
        "    for i in range(int(n)):\n"
        "        c.add(Rect(w=c.w, h={h}, name=f'cell{{i}}'), at=(0, i * 100))\n"
    )
    editor = start_editor(project, data)
    console = ConsoleClient(editor)
    (project / "prologue.py").write_text(source.format(h=40))
    console.ok("reload_prologue()")
    console.ok("s = Component(block, x=0, y=0, w=200, h=300, name='s')")
    wait_saved()
    console.close()
    stop_editor(editor)
    (project / "prologue.py").write_text(source.format(h=60))
    editor = start_editor(project, data)
    console = ConsoleClient(editor)
    try:
        console.wait_for("trust_question")
        console.send(type="trust_answer", trust=True)
        console.wait_for_notice("differs from its generator", timeout=10)
        lines = output(console.ok("path = export_package()"))
        assert any("component s is stale (code changed)" in line for line in lines), lines
        path = Path(console.value("path").strip("'"))
        cells = element(_only_scene(path), "s")
        assert [c["h"] for c in cells["children"]] == [40, 40]
    finally:
        console.close()
        stop_editor(editor)


def _only_scene(path: Path) -> dict:
    with zipfile.ZipFile(path) as package:
        listed = manifest(path)["scenes"]
        assert len(listed) == 1
        return json.loads(package.read(listed[0]["file"]))

