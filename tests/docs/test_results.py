"""HTML for stored results."""

from fairyflow_docs.results import shot_html

RESULT = {
    "key": "k",
    "kind": "shot",
    "shots": [{
        "file": "shot.png", "caption": "Switch the fill", "width": 600, "height": 400,
        "marks": [{"number": 1, "label": "Open the Style tab"}, {"number": None, "label": ""}],
    }],
}


def test_alt_text_lists_the_callouts():
    assert 'alt="Switch the fill. 1: Open the Style tab"' in shot_html(RESULT)


def test_a_shot_without_marks():
    page = shot_html({"key": "k", "kind": "shot", "shots": [{"file": "shot.png", "caption": "", "width": 1, "height": 1}]})
    assert 'alt="Editor screenshot"' in page
