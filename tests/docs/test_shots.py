"""Editor screenshots come from the real editor, captured by headless chromium."""

from fairyflow_docs import cache
from fairyflow_docs.examples import prepare_one


def test_a_cropped_shot_is_the_size_of_that_area(docs_root):
    outcome = prepare_one("shot", "Rect(x=900, y=500)", {"typed": "sel.x = 10", "crop": "console"})
    assert outcome.status == "run", outcome.message
    result = cache.load_result(outcome.key)
    assert result["kind"] == "shot"
    assert 300 < result["width"] < 1920 and 100 < result["height"] < 1080


def test_a_full_window_shot_is_1920_by_1080(docs_root):
    outcome = prepare_one("shot", "Rect().select()", {})
    assert outcome.status == "run", outcome.message
    result = cache.load_result(outcome.key)
    assert (result["width"], result["height"]) == (1920, 1080)


def test_width_scales_the_shot(docs_root):
    outcome = prepare_one("shot", "Rect()", {"width": "960"})
    assert outcome.status == "run", outcome.message
    assert cache.load_result(outcome.key)["width"] == 960


def test_a_setup_error_is_a_setup_failure(docs_root):
    outcome = prepare_one("shot", "Rect(colour='red')", {})
    assert (outcome.status, outcome.stage) == ("failed", "setup")


def test_an_unknown_region_is_an_option_failure(docs_root):
    outcome = prepare_one("shot", "Rect()", {"crop": "menu"})
    assert (outcome.status, outcome.stage) == ("failed", "options")


def test_a_region_missing_from_the_page_is_a_capture_failure(docs_root, monkeypatch):
    from fairyflow_docs import options

    monkeypatch.setattr(options, "REGIONS", (*options.REGIONS, "nowhere"))
    outcome = prepare_one("shot", "Rect()", {"crop": "nowhere"})
    assert (outcome.status, outcome.stage) == ("failed", "capture")
    assert "no nowhere area" in outcome.message
