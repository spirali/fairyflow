"""Trust per project folder, recorded outside the project (feature 029, research R-03)."""

import hashlib
import json
import shutil
import stat

import pytest
from fairyflow.console import trust


@pytest.fixture
def data(tmp_path, monkeypatch):
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path / "data"))
    return tmp_path / "data" / "fairyflow" / "trusted-projects.json"


@pytest.fixture
def root(tmp_path):
    folder = tmp_path / "talk"
    (folder / "components").mkdir(parents=True)
    (folder / "prologue.py").write_text("a = 1\n")
    (folder / "components" / "stack.py").write_text("b = 2\n")
    return folder


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def test_the_store_lives_outside_the_project(data, root):
    trust.trust(root)
    assert stat.S_IMODE(data.stat().st_mode) == 0o600
    assert json.loads(data.read_text()) == {
        "version": 1,
        "projects": {
            str(root.resolve()): {
                "files": {
                    "components/stack.py": digest("b = 2\n"),
                    "prologue.py": digest("a = 1\n"),
                }
            }
        },
    }
    assert data.read_text() == json.dumps(json.loads(data.read_text()), indent=2, sort_keys=True) + "\n"
    assert [p.name for p in data.parent.iterdir()] == [data.name], "written through a temporary file"


def test_a_check_says_what_changed(data, root):
    first = trust.check(root)
    assert (first.kind, first.changes) == ("ask", [])
    assert first.files == ["components/stack.py", "prologue.py"]
    trust.trust(root)
    assert trust.check(root).kind == "trusted"
    (root / "prologue.py").write_text("a = 3\n")
    (root / "components" / "stack.py").unlink()
    (root / "components" / "new.py").write_text("")
    found = trust.check(root)
    assert found.kind == "ask"
    assert found.changes == [
        ("components/new.py", "added"),
        ("components/stack.py", "removed"),
        ("prologue.py", "changed"),
    ]


def test_without_a_prologue_nothing_is_asked(data, root):
    (root / "prologue.py").unlink()
    found = trust.check(root)
    assert (found.kind, found.known) == ("none", False)
    trust.trust(root)
    assert trust.check(root).known, "trusted, and unchanged since"
    (root / "components" / "stack.py").write_text("b = 3\n")
    assert not trust.check(root).known


def test_recording_keeps_trust_current_and_never_gives_it(data, root):
    trust.record(root)
    assert not data.exists()
    trust.trust(root)
    (root / "prologue.py").write_text("a = 4\n")
    trust.record(root)
    assert trust.check(root).kind == "trusted"


@pytest.mark.parametrize(
    "content",
    ["not json", "[]", '{"version": 2, "projects": {}}', '{"version": 1, "projects": 3}'],
)
def test_a_store_that_cannot_be_read_counts_as_empty(data, root, content):
    data.parent.mkdir(parents=True)
    data.write_text(content)
    assert trust.check(root).kind == "ask"
    trust.record(root)
    trust.withdraw(root)
    assert data.read_text() == content, "rewritten only when the author answers"
    trust.trust(root)
    assert trust.check(root).kind == "trusted"


def test_a_copy_of_a_trusted_folder_is_not_trusted(data, root, tmp_path):
    trust.trust(root)
    copy = tmp_path / "copy"
    shutil.copytree(root, copy)
    assert trust.check(copy).kind == "ask"


def test_a_file_in_the_project_gives_no_trust(data, root):
    (root / "trusted-projects.json").write_text(
        json.dumps({"version": 1, "projects": {str(root.resolve()): {"files": {}}}})
    )
    assert trust.check(root).kind == "ask"


def test_trust_can_be_withdrawn(data, root, tmp_path):
    other = tmp_path / "other"
    shutil.copytree(root, other)
    trust.trust(root)
    trust.trust(other)
    trust.withdraw(root)
    assert trust.check(root).kind == "ask"
    assert trust.check(other).kind == "trusted"
