"""New drawings from the console (US3, amended 2026-11-10)."""

from pathlib import Path

from conftest import read_scene, wait_saved
from krita_support import errors, krita_console, krita_editor, programs  # noqa: F401


def images(project: Path) -> list[dict]:
    return [e for e in read_scene(project, "scene-1")["elements"] if e["kind"] == "image"]


def test_a_named_drawing_is_centered_and_opened(krita_console, krita_editor, programs):
    krita_console.ok('bird = Drawing("bird")')
    file = krita_editor.project / "assets" / "bird.kra"
    assert file.is_file()
    assert krita_console.value("(bird.x, bird.y, bird.w, bird.h)") == "(760, 390, 400, 300)"
    assert krita_console.value("bird.name") == "'bird'"
    assert programs.wait_for_calls(1) == [[str(file.absolute())]]
    wait_saved()
    assert images(krita_editor.project)[0]["path"] == "assets/bird.kra"


def test_a_size_position_and_no_opening(krita_console, krita_editor, programs):
    krita_console.ok('c = Drawing("cloud", w=200, h=120, x=100, y=80, open=False)')
    assert krita_console.value("(c.x, c.y, c.w, c.h)") == "(100, 80, 200, 120)"
    assert (krita_editor.project / "assets" / "cloud.kra").is_file()
    assert programs.wait_for_calls(1, timeout=1) == []


def test_an_unnamed_drawing_is_numbered(krita_console, krita_editor):
    krita_console.ok("Drawing(open=False)")
    assert (krita_editor.project / "assets" / "drawing1.kra").is_file()


def test_a_used_name_is_refused_before_any_file(krita_console, krita_editor):
    krita_console.ok('Drawing("bird", open=False)')
    lines = krita_console.run('Drawing("bird", open=False)')
    assert any("already used" in text for text in errors(lines))
    assert sorted(p.name for p in (krita_editor.project / "assets").iterdir()) == ["bird.kra"]


def test_a_failed_command_leaves_no_file_and_no_element(krita_console, krita_editor, programs):
    lines = krita_console.run("Drawing('bird')\nraise ValueError('stop')")
    assert any("stop" in text for text in errors(lines))
    assert not (krita_editor.project / "assets" / "bird.kra").exists()
    assert krita_console.value("len(scene.elements)") == "0"
    assert programs.wait_for_calls(1, timeout=1) == []


def test_bad_sizes_raise(krita_console):
    lines = krita_console.run("Drawing(w=0)")
    assert any("Drawing(): w must be greater than 0" in text for text in errors(lines))


def test_drawing_is_reserved_and_not_previewed(krita_console, krita_editor):
    lines = krita_console.run('r = Rect(w=10, h=10)\nr.name = "Drawing"')
    assert errors(lines)
    krita_console.send(type="console_preview", text="Drawing('bird')")
    krita_console.wait_for("console_preview")
    assert not (krita_editor.project / "assets").exists()


def test_undo_removes_the_element_and_keeps_the_file(krita_console, krita_editor):
    krita_console.ok('Drawing("bird", open=False)')
    krita_console.ok("undo()")
    assert krita_console.value("len(scene.elements)") == "0"
    assert (krita_editor.project / "assets" / "bird.kra").is_file()
