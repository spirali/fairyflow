"""Examples run in a real editor, as tests/python does."""

from pathlib import Path

from fairyflow_docs import cache, runner
from fairyflow_docs.examples import prepare_one


def test_cues_give_one_labelled_still_each(docs_root):
    outcome = prepare_one("slide", "Rect(x=100, y=100)\ncue('reveal')\nRect(x=500, y=100)", {"show": "cues"})
    assert outcome.status == "run", outcome.message
    result = cache.load_result(outcome.key)
    assert [s["label"] for s in result["stills"]] == ["Cue 1 · reveal", "Cue 2"]
    for still in result["stills"]:
        png = cache.result_dir(outcome.key) / still["file"]
        assert png.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_console_errors_are_setup_failures_with_the_console_message(docs_root):
    outcome = prepare_one("slide", "Rect(colour='red')", {})
    assert outcome.stage == "setup"
    assert "unexpected keyword argument 'colour'" in outcome.message


def test_a_missing_cue_is_a_moment_failure(docs_root):
    outcome = prepare_one("slide", "Rect()\ncue()", {"show": "9"})
    assert (outcome.status, outcome.stage) == ("failed", "moment")


def test_a_cached_example_starts_no_editor(docs_root, monkeypatch):
    first = prepare_one("slide", "Rect()", {})
    assert first.status == "run"

    def refuse(*args, **kwargs):
        raise AssertionError("an editor was started")

    monkeypatch.setattr(runner, "start", refuse)
    assert prepare_one("slide", "Rect()", {}).status == "reused"


def test_animate_records_frames_for_the_player(docs_root):
    source = "box = Rect()\ncue()\nbox.key(x=0, at=0)\nbox.key(x=800, at=0.5)"
    outcome = prepare_one("slide", source, {"animate": "animate"})
    assert outcome.status == "run", outcome.message
    player = cache.load_result(outcome.key)["player"]
    assert player["fps"] == 24
    assert [len(s["frames"]) for s in player["segments"]] == [1, 13]


def test_prologue_examples_are_trusted_without_a_prompt(docs_root):
    outcome = prepare_one("slide", "box = Rect()\ncallout('hi', box)", {"prologue": "callout.py"})
    assert outcome.status == "run", outcome.message


def test_nothing_is_written_to_the_users_config(docs_root, tmp_path, monkeypatch):
    home = tmp_path / "home"
    home.mkdir()
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.delenv("XDG_CONFIG_HOME", raising=False)
    monkeypatch.delenv("XDG_DATA_HOME", raising=False)
    outcome = prepare_one("slide", "Rect()", {"prologue": "callout.py"})
    assert outcome.status == "run", outcome.message
    assert list(home.rglob("*")) == []


def test_sample_assets_are_copied_into_the_project(docs_root):
    session = runner.start('Image("assets/photo.png", x=10, y=10)')
    try:
        assert (Path(session.project) / "assets/photo.png").is_file()
    finally:
        session.cleanup()
    assert not Path(session.folder).exists()
