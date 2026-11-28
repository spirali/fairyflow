"""`project.setup_code_editor()` writes one small file, only when asked (feature 029, FR-025)."""

import json
import sys
from pathlib import Path

import fairyflow as ff
from conftest import files_of, wait_saved


def config(editor):
    return editor.project / "pyrightconfig.json"


def test_it_writes_exactly_what_points_a_code_editor_to_the_package(editor, console):
    wait_saved()
    before = files_of(editor.project)
    lines = console.ok("project.setup_code_editor()")
    assert any("Wrote pyrightconfig.json" in line["text"] for line in lines)
    text = config(editor).read_text()
    package = Path(ff.__file__).resolve().parent.parent
    expected = {
        "extraPaths": [str(package)],
        "pythonVersion": f"{sys.version_info.major}.{sys.version_info.minor}",
    }
    assert json.loads(text) == expected
    assert text == json.dumps(expected, indent=2, sort_keys=True) + "\n"
    wait_saved()
    assert files_of(editor.project) == {**before, "pyrightconfig.json": text.encode()}
    assert not any(line["kind"] == "result" for line in lines), "no change to the document"
    assert not console.state["can_undo"]

    again = console.ok("project.setup_code_editor()")
    assert config(editor).read_text() == text
    assert any("already" in line["text"] for line in again)


def test_a_file_with_other_content_is_left_alone(editor, console):
    config(editor).write_text('{"strict": true}\n')
    error = console.errors("project.setup_code_editor()")[0]
    assert "pyrightconfig.json already exists" in error
    assert '"extraPaths"' in error, "shows what it would write"
    assert config(editor).read_text() == '{"strict": true}\n'
