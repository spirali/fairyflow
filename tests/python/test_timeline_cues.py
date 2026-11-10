"""Cues and segments from the console (User Story 1)."""


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def segments(console):
    return console.state["segments"]


def test_a_scene_starts_with_one_segment(console):
    assert len(segments(console)) == 1
    assert console.value("len(scene.segments)") == "1"


def test_cues_on_a_static_scene_add_segments(console):
    console.ok("cue()\ncue()\ncue()")
    assert len(segments(console)) == 4
    assert console.state["current_segment"] == 3
    assert console.value("playhead.segment") == "4"


def test_a_cue_splits_a_segment_at_the_playhead(console):
    console.ok("r = Rect()\nr.key(x=0, at=0)\nr.key(x=100, at=1)")
    console.ok("playhead.time = 0.5")
    console.ok('cue("reveal")')
    assert [s["cue"] for s in segments(console)] == ["reveal", None]
    assert [s["duration_ms"] for s in segments(console)] == [500, 500]


def test_cue_names_are_read_and_changed(console):
    console.ok('cue("first")')
    assert console.value("scene.segments[0].cue") == "'first'"
    assert console.value('scene.segments["first"].number') == "1"
    console.ok('scene.segments[0].cue = "renamed"')
    assert segments(console)[0]["cue"] == "renamed"


def test_a_duplicate_cue_name_is_refused(console):
    console.ok('cue("a")')
    assert errors(console.run('cue("a")'))
    assert len(segments(console)) == 2


def test_each_cue_command_is_one_undo_step(console):
    console.ok("cue()")
    console.ok("cue()")
    console.ok("undo()")
    assert len(segments(console)) == 2


def test_deleting_a_cue_merges(console):
    console.ok("cue()")
    console.ok("scene.segments[0].delete_cue()")
    assert len(segments(console)) == 1
    console.ok("undo()")
    assert len(segments(console)) == 2


def test_the_last_segment_has_no_cue(console):
    assert errors(console.run("scene.segments[0].delete_cue()"))


def test_the_playhead_can_be_moved(console):
    console.ok("cue()\ncue()")
    console.ok("playhead.go(1)")
    assert console.state["current_segment"] == 0
    console.ok('scene.segments[0].cue = "start"')
    console.ok('playhead.go("start")')
    assert console.value("playhead.segment") == "1"


def test_moving_the_playhead_is_not_an_undo_step(console):
    console.ok("cue()")
    console.ok("playhead.go(1)")
    console.ok("undo()")
    assert len(segments(console)) == 1


def test_a_segment_out_of_range_is_refused(console):
    assert errors(console.run("playhead.go(9)"))


def test_summaries_count_cues(console):
    lines = console.ok("cue()")
    assert [line["text"] for line in lines if line["kind"] == "result"] == ["✓ added 1 cue"]
