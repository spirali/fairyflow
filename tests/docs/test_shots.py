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


GRADIENT_STEPS = """Rect(fill="tomato").select()
--- gui
click tab "Style"
select combobox "fill mode" gradient
mark combobox "fill mode" 1 "Switch the fill to gradient"
shot "First"
click testid:swatch-fill_stop_2
mark testid:color-picker"""


def test_gui_steps_take_a_picture_per_shot(docs_root):
    outcome = prepare_one("shot", GRADIENT_STEPS, {"crop": "properties"})
    assert outcome.status == "run", outcome.message
    result = cache.load_result(outcome.key)
    assert [s["caption"] for s in result["shots"]] == ["First", ""]
    assert [s["file"] for s in result["shots"]] == ["shot.png", "shot2.png"]
    # The label left of the panel widens the crop beyond the panel itself.
    plain = cache.load_result(prepare_one("shot", "Rect().select()", {"crop": "properties"}).key)
    assert result["shots"][0]["width"] > plain["width"]


def test_auto_crop_is_around_the_marks(docs_root):
    outcome = prepare_one("shot", 'Rect().select()\n--- gui\nmark tab "Position"', {"crop": "auto"})
    assert outcome.status == "run", outcome.message
    result = cache.load_result(outcome.key)
    assert result["width"] < 300 and result["height"] < 150


def test_a_missing_element_fails_naming_the_step(docs_root):
    outcome = prepare_one("shot", 'Rect().select()\n--- gui\nclick button "Nowhere"', {})
    assert (outcome.status, outcome.stage) == ("failed", "capture")
    assert 'step "click button "Nowhere""' in outcome.message


def test_shots_are_taken_at_twice_their_shown_size(docs_root):
    from fairyflow_docs.shots import _png_size

    outcome = prepare_one("shot", "Rect()", {"width": "960"})
    result = cache.load_result(outcome.key)
    shot = result["shots"][0]
    assert (shot["width"], shot["height"]) == (960, 540)
    assert _png_size(cache.result_dir(outcome.key) / shot["file"]) == (1920, 1080)
