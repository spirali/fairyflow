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


@pytest.mark.parametrize("key", ["typed", "crop"])
def test_shot_options_only_on_shots(key):
    with pytest.raises(OptionError, match="only works on fairyflow-shot"):
        parse_options("slide", {key: "console"})


def test_show_code_works_on_both_kinds():
    assert parse_options("slide", {}).show_code is True
    assert parse_options("slide", {"show_code": "false"}).show_code is False
    assert parse_options("shot", {"show_code": "false"}).show_code is False
    with pytest.raises(OptionError, match="show_code must be true or false"):
        parse_options("slide", {"show_code": "maybe"})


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


def test_gui_steps_follow_the_marker():
    from fairyflow_docs.options import parse_example

    code, options = parse_example("shot", 'Rect()\n--- gui\nclick tab "Style"\n# a comment\n\nmark testid:x 2 "Here"', {})
    assert code == "Rect()"
    assert [s["action"] for s in options.steps] == ["click", "mark"]
    assert options.steps[0]["target"] == {"by": "role", "role": "tab", "name": "Style"}
    assert options.steps[1]["target"] == {"by": "testid", "name": "x"}
    assert (options.steps[1]["number"], options.steps[1]["label"]) == (2, "Here")


def test_steps_change_the_cache_key_input():
    from fairyflow_docs.options import parse_example

    one = parse_example("shot", "Rect()\n--- gui\nclick tab \"Style\"", {})[1]
    two = parse_example("shot", "Rect()\n--- gui\nclick tab \"Position\"", {})[1]
    assert one.normalized() != two.normalized()


@pytest.mark.parametrize(
    ("step", "message"),
    [
        ("jump button \"x\"", "the action is one of"),
        ("click button", "needs a quoted name"),
        ("click #id", "an element is"),
        ("click region:menu", "region is one of"),
        ("select combobox \"fill mode\"", "one value"),
        ("press", "one key"),
        ("click button \"x\" extra", "unexpected"),
        ("click button \"x", "No closing quotation"),
    ],
)
def test_bad_steps(step, message):
    from fairyflow_docs.options import parse_example

    with pytest.raises(OptionError, match=message):
        parse_example("shot", f"Rect()\n--- gui\n{step}", {})


def test_steps_only_on_shots():
    from fairyflow_docs.options import parse_example

    with pytest.raises(OptionError, match="only work on fairyflow-shot"):
        parse_example("slide", "Rect()\n--- gui\npress Enter", {})


def test_auto_crop_needs_a_mark():
    from fairyflow_docs.options import parse_example

    with pytest.raises(OptionError, match="needs a mark"):
        parse_example("shot", "Rect()", {"crop": "auto"})
    assert parse_example("shot", "Rect()\n--- gui\nmark region:canvas", {"crop": "auto"})[1].crop == "auto"
