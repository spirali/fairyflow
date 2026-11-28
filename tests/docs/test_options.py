import pytest
from fairyflow_docs.options import Moment, OptionError, parse_moments, parse_options


def test_defaults():
    slide = parse_options("slide", {})
    assert slide.show == (Moment("final"),)
    assert slide.width == 960
    assert slide.position == "bottom"
    assert slide.animate is None and not slide.video
    shot = parse_options("shot", {})
    assert shot.width == 1920
    assert shot.show_code is True
    assert shot.crop is None


def test_every_moment_form():
    assert parse_moments("final,cues,2,reveal,3@0.5") == (
        Moment("final"),
        Moment("cues"),
        Moment("cue", segment=2),
        Moment("cue", name="reveal"),
        Moment("at", segment=3, seconds=0.5),
    )


@pytest.mark.parametrize("text", ["0", "x y", "2@", "", "1,,2", "0@1"])
def test_bad_moments(text):
    with pytest.raises(OptionError):
        parse_moments(text)


def test_unknown_option_is_an_error():
    with pytest.raises(OptionError, match="unknown option colour"):
        parse_options("slide", {"colour": "red"})


@pytest.mark.parametrize("raw", [{"show": "1", "animate": "animate"}, {"show": "1", "video": "video"},
                                 {"animate": "all", "video": "video"}])
def test_modes_are_exclusive(raw):
    with pytest.raises(OptionError, match="cannot be combined"):
        parse_options("slide", raw)


@pytest.mark.parametrize("key", ["typed", "crop", "show_code"])
def test_shot_options_only_on_shots(key):
    with pytest.raises(OptionError, match="only works on fairyflow-shot"):
        parse_options("slide", {key: "console"})


def test_crop_must_be_a_region():
    assert parse_options("shot", {"crop": "timeline"}).crop == "timeline"
    with pytest.raises(OptionError, match="crop is one of"):
        parse_options("shot", {"crop": "menu"})


def test_animate_forms():
    assert parse_options("slide", {"animate": "animate"}).animate == "all"
    assert parse_options("slide", {"animate": "2-3"}).animate == (2, 3)
    assert parse_options("slide", {"animate": "2"}).animate == (2, 2)
    with pytest.raises(OptionError):
        parse_options("slide", {"animate": "3-2"})


def test_highlight_options_pass_through():
    parsed = parse_options("slide", {"hl_lines": "1 2", "title": "x.py"})
    assert parsed.highlight == {"hl_lines": "1 2", "title": "x.py"}


def test_normalized_ignores_presentation_only_options():
    a = parse_options("slide", {"show": "cues", "hl_lines": "1", "position": "top"})
    b = parse_options("slide", {"show": "cues"})
    assert a.normalized() == b.normalized()
    assert a.normalized() != parse_options("slide", {"show": "final"}).normalized()
