"""Programs per file type from the console (US5)."""

import tomllib

from conftest import wait_saved
from krita_support import errors, krita_console, krita_editor, programs  # noqa: F401


def test_editors_show_only_the_projects_entries(krita_console):
    assert krita_console.value("project.editors") == "{}"


def test_setting_editors_is_one_undo_step_and_is_saved(krita_console, krita_editor):
    lines = krita_console.ok('project.editors = {".SVG": "draw", "kra": ["flatpak", "run", "x"]}')
    assert any("changed 1 setting" in line["text"] for line in lines)
    assert krita_console.value("project.editors") == "{'kra': ['flatpak', 'run', 'x'], 'svg': 'draw'}"
    wait_saved()
    manifest = tomllib.loads((krita_editor.project / "project.toml").read_text())
    assert manifest["editors"] == {"kra": ["flatpak", "run", "x"], "svg": "draw"}
    krita_console.ok("undo()")
    assert krita_console.value("project.editors") == "{}"


def test_bad_editor_settings_raise(krita_console):
    for bad in ('{"svg": ""}', '{"svg": 3}', '{"a/b": "x"}', '"draw"'):
        lines = krita_console.run(f"project.editors = {bad}")
        assert errors(lines), bad


def test_a_file_type_with_no_program_says_how_to_set_one(krita_console, krita_editor):
    assets = krita_editor.project / "assets"
    assets.mkdir()
    (assets / "photo.jpg").write_bytes(b"x")
    krita_console.ok('p = Image("assets/photo.jpg", w=10, h=10)')
    lines = krita_console.run("p.edit()")
    assert errors(lines) == [
        "No program is set for .jpg files. Set one under [editors] in project.toml."
    ]


def test_a_projects_program_asks_first_in_the_console(krita_console, krita_editor, programs):
    programs.add("draw")
    assets = krita_editor.project / "assets"
    assets.mkdir()
    (assets / "a.svg").write_text('<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>')
    krita_console.ok('project.editors = {"svg": ["draw", "--fast"]}')
    krita_console.ok('v = Image("assets/a.svg")')
    krita_console.messages.clear()
    krita_console.send(type="console_run", text="v.edit()")
    question = krita_console.wait_for("confirm_program")
    assert question["origin"] == "console"
    assert question["program"] == ["draw", "--fast"]
    assert programs.wait_for_calls(1, timeout=0.5) == []

    krita_console.send(type="confirm_program_answer", request=question["request"], allow=True)
    calls = programs.wait_for_calls(1)
    assert calls == [["--fast", str((assets / "a.svg").absolute())]]
    allowed = tomllib.loads(
        (krita_editor.project.parent / "config" / "fairyflow" / "allowed-editors.toml").read_text()
    )
    assert list(allowed.values())[0]["allowed"] == [["draw", "--fast"]]
