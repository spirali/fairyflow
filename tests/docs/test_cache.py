from fairyflow_docs import cache
from fairyflow_docs.examples import prepare_one
from fairyflow_docs.options import parse_options


def key(source="Rect()", raw=None, kind="slide"):
    return cache.example_key(kind, source, parse_options(kind, raw or {}))


def test_key_follows_source_and_options_but_not_their_order(docs_root):
    base = key("Rect()", {"show": "cues", "width": "640"})
    assert key("Rect()", {"width": "640", "show": "cues"}) == base
    assert key("Rect(x=1)", {"show": "cues", "width": "640"}) != base
    assert key("Rect()", {"show": "final", "width": "640"}) != base


def test_presentation_options_do_not_change_the_key(docs_root):
    assert key("Rect()", {"hl_lines": "1", "position": "top"}) == key("Rect()")


def test_key_follows_the_tooling(docs_root, monkeypatch):
    before = key()
    monkeypatch.setattr(cache, "tooling_hash", lambda: "changed")
    assert key() != before


def test_key_follows_the_editor_build(docs_root, monkeypatch):
    before = key()
    monkeypatch.setattr(cache, "tool_identity", lambda: "another build")
    assert key() != before


def test_key_follows_referenced_samples_and_prologue(docs_root):
    source = 'Image("assets/photo.png")'
    before = key(source)
    (docs_root / "docs/assets/samples/photo.png").write_bytes(b"different")
    assert key(source) != before
    with_prologue = key("callout(rect1)", {"prologue": "callout.py"})
    (docs_root / "docs/assets/samples/callout.py").write_text("# changed\n")
    assert key("callout(rect1)", {"prologue": "callout.py"}) != with_prologue


def test_unreferenced_samples_do_not_change_the_key(docs_root):
    before = key("Rect()")
    (docs_root / "docs/assets/samples/photo.png").write_bytes(b"different")
    assert key("Rect()") == before


def test_failures_are_recorded_for_one_run_only(docs_root):
    outcome = prepare_one("slide", "Rect(colour='red')", {})
    assert outcome.status == "failed"
    assert cache.load_result(outcome.key) is None
    assert cache.load_failure(outcome.key)["stage"] == "setup"
    cache.clear_failures()
    assert cache.load_failure(outcome.key) is None
