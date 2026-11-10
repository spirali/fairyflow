"""Opening an image in its program from the console (US2)."""

import shutil
from pathlib import Path

from krita_support import errors, krita_console, krita_editor, programs  # noqa: F401

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"


def place(editor, source: Path, name: str) -> str:
    assets = editor.project / "assets"
    assets.mkdir(exist_ok=True)
    shutil.copy(source, assets / name)
    return f"assets/{name}"


def test_edit_starts_the_program_after_the_command(krita_console, krita_editor, programs):
    path = place(krita_editor, FIXTURES / "kra" / "small.kra", "d.kra")
    krita_console.ok(f'img = Image("{path}")')
    krita_console.ok("img.edit()")
    calls = programs.wait_for_calls(1)
    assert calls == [[str((krita_editor.project / path).absolute())]]


def test_edit_is_not_an_undo_step(krita_console, krita_editor, programs):
    path = place(krita_editor, FIXTURES / "kra" / "small.kra", "d.kra")
    krita_console.ok(f'img = Image("{path}")')
    krita_console.ok("img.edit()")
    programs.wait_for_calls(1)
    krita_console.ok("undo()")
    assert krita_console.value("len(scene.elements)") == "0"


def test_a_failed_command_opens_nothing(krita_console, krita_editor, programs):
    path = place(krita_editor, FIXTURES / "kra" / "small.kra", "d.kra")
    krita_console.ok(f'img = Image("{path}")')
    lines = krita_console.run("img.edit()\nraise ValueError('stop')")
    assert any("stop" in text for text in errors(lines))
    assert programs.wait_for_calls(1, timeout=1) == []


def test_only_images_can_be_edited(krita_console):
    krita_console.ok("r = Rect(w=10, h=10)")
    lines = krita_console.run("r.edit()")
    assert any("TypeError" in text and "only an image" in text for text in errors(lines))


def test_already_open_and_start_failures_are_console_output(krita_console, krita_editor, programs):
    path = place(krita_editor, FIXTURES / "kra" / "small.kra", "d.kra")
    krita_console.ok(f'img = Image("{path}")')
    krita_console.ok("img.edit()")
    programs.wait_for_calls(1)
    lines = krita_console.run("img.edit()")
    assert errors(lines) == ["d.kra is already open in krita."]
    jpg = place(krita_editor, FIXTURES / "content" / "gradient.png", "photo.jpg")
    krita_console.ok(f'photo = Image("{jpg}")')
    lines = krita_console.run("photo.edit()")
    assert errors(lines) == [
        "No program is set for .jpg files. Set one under [editors] in project.toml."
    ]


def test_edit_is_not_run_by_the_preview(krita_console, krita_editor, programs):
    path = place(krita_editor, FIXTURES / "kra" / "small.kra", "d.kra")
    krita_console.ok(f'img = Image("{path}")')
    krita_console.send(type="console_preview", text="img.edit()")
    krita_console.wait_for("console_preview")
    assert programs.wait_for_calls(1, timeout=1) == []
