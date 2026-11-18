"""Copy, cut, paste and `copy_to()` (feature 016, US2)."""

from conftest import files_of, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def output(lines):
    return [line["text"] for line in lines if line["kind"] == "output"]


def top(console):
    return console.value("[e.id for e in scene.elements]")


def test_copy_changes_nothing_and_makes_no_undo_step(console):
    console.ok("a = Rect(10, 20, 100, 50)")
    console.ok("a.copy()")
    assert top(console) == "['rect1']"
    console.ok("undo()")  # removes the rectangle: the copy was not a step of its own
    assert top(console) == "[]"


def test_the_clipboard_reaches_the_next_cell_and_pastes_after_the_selection(console):
    console.ok("a = Rect(10, 20, 100, 50); b = Rect(200, 20, 100, 50); a.select()")
    console.ok("a.copy()")
    console.ok("copies = paste()")
    assert top(console) == "['rect1', 'rect3', 'rect2']"
    assert console.value("(copies[0].x, copies[0].y)") == "(10, 20)"
    assert console.value("[e.id for e in sel]") == "['rect3']"


def test_paste_goes_into_a_selected_group_and_otherwise_to_the_end(console):
    console.ok("a = Rect(10, 20, 100, 50); g = Group(Rect(0, 0, 5, 5)); b = Rect(200, 20, 100, 50)")
    console.ok("a.copy()")
    console.ok("g.select()")
    console.ok("paste()")
    assert console.value("len(g.children)") == "2"
    assert console.value("g.children[1].kind") == "'rect'"
    console.ok("b.select()")
    console.ok("paste()")
    assert console.value("scene.elements[-1].kind") == "'rect'"
    assert console.value("len(scene.elements)") == "4"


def test_pasting_twice_makes_two_independent_sets_and_reports_the_names(console):
    console.ok("a = Rect(10, 20, 100, 50, name='title')")
    console.ok("a.copy()")
    first = console.run("paste()")
    second = console.run("paste()")
    assert errors(first) == [] and errors(second) == []
    assert output(first) == ['name "title" dropped (taken)']
    assert output(second) == ['name "title" dropped (taken)']
    assert console.value("len(scene.elements)") == "3"


def test_what_was_copied_is_pasted_even_after_the_source_changes(console):
    console.ok("a = Rect(10, 20, 100, 50, fill='red')")
    console.ok("a.copy()")
    console.ok("a.fill = 'blue'; a.x = 500")
    console.ok("copies = paste()")
    assert console.value("(copies[0].fill, copies[0].x)") == "('#ff0000ff', 10)"
    console.ok("a.delete()")
    console.ok("again = paste()")
    assert console.value("again[0].fill") == "'#ff0000ff'"


def test_cut_removes_the_set_in_one_step_and_paste_brings_it_back(console):
    console.ok("a = Rect(10, 20, 100, 50); b = Rect(200, 20, 100, 50)")
    console.ok("note = Text('hi'); note.left = a.right + (10, 0)")
    console.ok("Collection([a, note]).cut()")
    assert top(console) == "['rect2']"
    console.ok("undo()")
    assert console.value("len(scene.elements)") == "3"
    console.ok("redo()")
    back = console.run("both = paste()")
    assert errors(back) == []
    assert console.value("len(both)") == "2"
    # The pasted note follows the pasted rectangle.
    console.ok("both[0].move(0, 200)")
    assert console.value("round(both[1].left.x - both[0].right.x)") == "10"


def test_cutting_an_element_others_follow_behaves_as_delete(console):
    console.ok("a = Rect(10, 20, 100, 50); note = Text('hi'); note.left = a.right + (10, 0)")
    console.ok("x0 = note.x")
    console.ok("a.cut()")
    assert top(console) == "['text1']"
    assert console.value("note.x == x0") == "True"


def test_pasting_an_empty_clipboard_says_so(console):
    lines = console.run("paste()")
    assert errors(lines) == ["ValueError: paste(): the clipboard is empty"]


def test_copy_to_another_scene_fixes_outside_relations_and_drops_missing_keys(console):
    console.ok("box = Rect(100, 100, 100, 50, name='box')")
    console.ok("note = Text('hi', name='note'); note.left = box.right + (10, 0)")
    console.ok("note.key(opacity=0, at=0); cue(); note.key(opacity=1, at=0.5)")
    console.ok("outro = project.add_scene('outro')")
    console.ok("outro.Rect(0, 0, 10, 10, name='note')")
    lines = console.run("copies = note.copy_to(outro)")
    assert errors(lines) == []
    assert output(lines) == ['1 relation fixed in place; name "note" dropped (taken); 1 key dropped (scene has fewer segments)']
    assert console.value("[e.id for e in outro.elements]") == "['rect1', 'text1']"
    assert console.value("copies.name") == "None"
    # The copy is where the original is, within the rounding of stored coordinates.
    assert console.value("abs(copies.x - note.x) < 0.1 and abs(copies.y - note.y) < 0.1") == "True"
    # Copying changed only the other scene, and in one step.
    console.ok("undo()")
    assert console.value("[e.id for e in outro.elements]") == "['rect1']"
    first = "[e.id for e in project.scenes['scene-1'].elements]"
    assert console.value(first) == "['rect1', 'text1']"


def test_copy_to_names_are_kept_where_free(console):
    console.ok("a = Rect(0, 0, 10, 10, name='logo')")
    console.ok("other = project.add_scene('other')")
    console.ok("c = a.copy_to(other)")
    assert console.value("c.name") == "'logo'"


def test_copy_to_a_parent_group_appends_to_it(console):
    console.ok("a = Rect(0, 0, 10, 10)")
    console.ok("other = project.add_scene('other')")
    console.ok("col = other.Column(other.Rect(w=20, h=20))")
    console.ok("c = a.copy_to(other, parent=col)")
    assert console.value("[x.id for x in col.children][-1] == c.id") == "True"
    lines = console.run("a.copy_to(other, parent=a)")
    assert errors(lines) == ['ValueError: rect1.copy_to(): parent must be a group in scene "other"']


def test_copy_to_a_parent_of_another_scene_is_refused(console):
    console.ok("g = Group(Rect(0, 0, 10, 10)); other = project.add_scene('other')")
    lines = console.run("g.children[0].copy_to(other, parent=g)")
    assert errors(lines) == ['ValueError: rect1.copy_to(): parent must be a group in scene "other"']


def test_a_copy_and_delete_round_trip_leaves_the_scene_files_unchanged(console, editor):
    console.ok("a = Rect(10, 20, 100, 50, fill='red'); b = Text('hi'); b.left = a.right + (10, 0)")
    wait_saved()
    before = files_of(editor.project)
    console.ok("Collection([a, b]).copy()")
    console.ok("pasted = paste()")
    console.ok("pasted.delete()")
    wait_saved()
    assert files_of(editor.project) == before
