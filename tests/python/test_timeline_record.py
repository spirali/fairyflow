"""Record mode and editing at the playhead through the window (User Story 5)."""

import pytest


def echoes(client):
    return [m["text"] for m in client.messages if m["type"] == "console_line" and m["kind"] == "echo"]


def drag(client, start, end):
    client.send(type="pointer_down", x=start[0], y=start[1], tool="select", extend=False)
    client.send(type="pointer_move", x=end[0], y=end[1])
    client.send(type="pointer_up", x=end[0], y=end[1])
    client.wait_for("console_line")


@pytest.fixture
def box(console):
    console.ok("r = Rect(x=100, y=100, w=100, h=100)")
    return console


def record(client, on=True):
    client.send(type="set_record", on=on)
    client.wait_for("state")


def test_record_at_a_segment_end_animates_into_that_cue(box):
    record(box)
    drag(box, (150, 150), (250, 150))
    assert len(box.state["segments"]) == 1
    assert box.value("[k[:3] for k in r.keys('x')]") == "[(1, 0.0, 100), (1, 0.5, 200)]"


def test_the_element_stays_where_it_was_dropped(box):
    record(box)
    drag(box, (150, 150), (250, 150))
    assert box.value("r.x") == "200"
    assert box.value("playhead.time") == "0.5"


def test_a_transition_stays_in_the_current_segment(box):
    box.ok("cue()")
    box.ok("playhead.go(1)")
    record(box)
    drag(box, (150, 150), (250, 150))
    assert len(box.state["segments"]) == 2
    assert box.value("r.keys('x')[0][0]") == "1"


def test_a_long_segment_moves_over_its_whole_length(box):
    box.ok("r.key(y=100, at=0)\nr.key(y=100, at=2)")
    box.ok("playhead.time = 2")
    record(box)
    drag(box, (150, 150), (250, 150))
    assert box.value("[k[1] for k in r.keys('x')]") == "[0.0, 2.0]"
    assert box.state["segments"][0]["duration_ms"] == 2000


def test_a_property_changed_at_the_end_of_a_retimed_segment_starts_at_zero(box):
    box.ok("r.key(y=100, at=0)\nr.key(y=100, at=0.5)")
    box.ok("scene.segments[0].duration = 1.5")
    box.ok("playhead.time = 1.5")
    record(box)
    drag(box, (150, 150), (250, 150))
    assert box.value("[k[1] for k in r.keys('x')]") == "[0.0, 1.5]"


def test_elements_changed_at_one_cue_move_together(box):
    box.ok("o = Rect(x=600, y=100, w=100, h=100)")
    record(box)
    drag(box, (150, 150), (250, 150))
    drag(box, (650, 150), (750, 150))
    assert box.value("[k[1] for k in r.keys('x')]") == "[0.0, 0.5]"
    assert box.value("[k[1] for k in o.keys('x')]") == "[0.0, 0.5]"
    assert box.state["segments"][0]["duration_ms"] == 500


def test_a_second_drag_at_the_cue_updates_the_end(box):
    record(box)
    drag(box, (150, 150), (250, 150))
    drag(box, (250, 150), (300, 150))
    assert box.value("[k[1:3] for k in r.keys('x')]") == "[(0.0, 100), (0.5, 250)]"


def test_record_inside_a_segment_adds_a_key(box):
    box.ok("r.key(y=0, at=0)\nr.key(y=500, at=1)")
    box.ok("playhead.time = 0.5")
    record(box)
    # The element is halfway down at y=250 here.
    drag(box, (150, 300), (250, 300))
    assert box.value("[k[1:3] for k in r.keys('x')]") == "[(0.5, 200)]"


def test_record_applies_to_console_assignments(box):
    record(box)
    box.ok("r.opacity = 0.5")
    assert len(box.state["segments"]) == 1
    assert box.value("r.keys('opacity')[1][2]") == "0.5"
    assert box.value("r.opacity") == "0.5"


def test_with_record_off_a_drag_between_keys_shifts_the_track(box):
    box.ok('r.key(x=0, at=0, ease="linear")\nr.key(x=100, at=1, ease="linear")')
    box.ok("playhead.time = 0.5")
    drag(box, (80, 150), (102, 150))
    assert box.value("[k[2] for k in r.keys('x')]") == "[22, 122]"


def test_the_transition_uses_the_project_settings(tmp_path):
    from conftest import ConsoleClient, start_editor, stop_editor

    project = tmp_path / "talk"
    project.mkdir()
    (project / "project.toml").write_text(
        'schema_version = 9\nresolution = [1920, 1080]\nscenes = []\n\n'
        'transition_ms = 250\ntransition_ease = "linear"\n'
    )
    (project / "scenes").mkdir()
    (project / "scenes/a.json").write_text('{"schema_version": 9, "id": "aaaa", "elements": []}\n')
    (project / "project.toml").write_text(
        'schema_version = 9\nresolution = [1920, 1080]\nscenes = ["a"]\n\n'
        'transition_ms = 250\ntransition_ease = "linear"\n'
    )
    editor = start_editor(project)
    client = ConsoleClient(editor)
    try:
        client.ok("r = Rect()")
        record(client)
        client.ok("r.opacity = 0.5")
        assert client.value("r.keys('opacity')[1][1:]") == "(0.25, 0.5, 'linear')"
    finally:
        client.close()
        stop_editor(editor)


def test_the_echo_of_a_drag_reproduces_it(box):
    box.ok('r.key(x=0, at=0, ease="linear")\nr.key(x=100, at=1, ease="linear")')
    box.ok("playhead.time = 0.5")
    box.messages.clear()
    drag(box, (80, 150), (102, 150))
    assert echoes(box) == ["rect1.move(22, 0)"]
    first = box.value("r.keys('x')")
    box.ok("undo()")
    box.ok("rect1.move(22, 0)")
    assert box.value("r.keys('x')") == first


def test_a_stroke_can_be_added_with_rec_on(box):
    record(box)
    box.ok("r.stroke = ('#ff0000', 3)")
    assert box.value("[k[1:3] for k in r.keys('stroke_width')]") == "[(0.0, 2), (0.5, 3)]"


def test_keys_on_a_stroke_the_element_lacks_give_it_the_stroke(box):
    record(box)
    box.ok("r.stroke = ('#ff0000', 3)")
    assert box.value("r.stroke") == "('#ff0000ff', 3)"
    assert "'type': 'stroke'" in str(box.view("rect1"))


def test_a_keyed_stroke_can_be_switched_off_again(box):
    record(box)
    box.ok("r.stroke = ('#ff0000', 3)")
    outcome = box.panel_edit(["rect1"], {"type": "switch", "member": "stroke", "on": False})
    assert outcome["type"] == "property_applied", outcome
    assert box.value("r.stroke") == "None"
    assert box.value("r.keys('stroke_width')") == "[]"


def test_the_fill_can_be_switched_off_with_rec_on_and_when_keyed(box):
    record(box)
    out = box.panel_edit(["rect1"], {"type": "switch", "member": "fill", "on": False})
    assert out["type"] == "property_applied", out
    assert box.value("r.fill") == "None"
    box.ok("r.fill = 'green'")
    out = box.panel_edit(["rect1"], {"type": "switch", "member": "fill", "on": False})
    assert out["type"] == "property_applied", out
    assert box.value("r.fill") == "None"
