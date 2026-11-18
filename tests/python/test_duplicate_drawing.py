"""Copying a drawing: its `.kra` file is copied or shared (feature 016, FR-009)."""

from krita_support import errors, krita_console, krita_editor, programs  # noqa: F401


def assets(editor) -> list[str]:
    return sorted(p.name for p in (editor.project / "assets").iterdir() if not p.name.startswith("."))


def test_a_duplicate_of_a_drawing_gets_its_own_file(krita_console, krita_editor):
    krita_console.ok('sketch = Drawing("sketch", open=False)')
    krita_console.ok("copy = sketch.duplicate()")
    assert assets(krita_editor) == ["sketch.kra", "sketch2.kra"]
    assert krita_console.value("copy.path") == "'assets/sketch2.kra'"
    assert krita_console.value("sketch.path") == "'assets/sketch.kra'"
    assert (krita_editor.project / "assets" / "sketch2.kra").read_bytes() == (
        krita_editor.project / "assets" / "sketch.kra"
    ).read_bytes()


def test_a_shared_drawing_keeps_the_file(krita_console, krita_editor):
    krita_console.ok('sketch = Drawing("sketch", open=False)')
    krita_console.ok('copy = sketch.duplicate(drawings="share")')
    assert assets(krita_editor) == ["sketch.kra"]
    assert krita_console.value("copy.path") == "'assets/sketch.kra'"


def test_a_failing_cell_leaves_no_file_behind(krita_console, krita_editor):
    krita_console.ok('sketch = Drawing("sketch", open=False)')
    lines = krita_console.run("sketch.duplicate(); 1/0")
    assert errors(lines)
    assert assets(krita_editor) == ["sketch.kra"]
    assert krita_console.value("len(scene.elements)") == "1"


def test_undoing_a_drawing_duplicate_removes_the_copy_but_leaves_the_file(krita_console, krita_editor):
    krita_console.ok('sketch = Drawing("sketch", open=False)')
    krita_console.ok("sketch.duplicate()")
    krita_console.ok("undo()")
    assert krita_console.value("len(scene.elements)") == "1"
    # No element uses the new file any more; the file is left to the asset handling (FR-009).
    assert krita_console.value("[e.path for e in scene.elements]") == "['assets/sketch.kra']"
    assert "sketch2.kra" in assets(krita_editor)
