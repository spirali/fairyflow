"""`align_to` on selections and collections (feature 015, US7)."""


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def test_a_selection_aligns_every_element_in_one_undo_step(console):
    console.ok("c = Column(Rect(w=100, h=40), Rect(w=60, h=40), x=100, y=100)")
    console.ok("Collection(c.children).select()")
    before = [console.value(f"c.children[{i}].x") for i in (0, 1)]
    console.ok("sel.align_to(x=1)")
    right = [float(console.value(f"c.children[{i}].right.x")) for i in (0, 1)]
    assert right[0] == right[1], "both are aligned right"
    console.ok("undo()")
    assert [console.value(f"c.children[{i}].x") for i in (0, 1)] == before


def test_an_element_that_is_the_target_stays(console):
    console.ok("a = Rect(x=100, y=100, w=400, h=400); b = Rect(x=900, y=900, w=50, h=50)")
    console.ok("Collection([a, b]).align_to(x=0.5, y=0.5, to=a)")
    assert console.value("a.x") == "100"
    assert console.value("b.center.x") == console.value("a.center.x")


def test_a_failure_on_one_element_changes_nothing(console):
    console.ok("c = Column(Rect(w=100, h=40), Rect(w=60, h=40), x=100, y=100)")
    console.ok("free = Rect(x=800, y=100)")
    before = console.value("free.x")
    lines = console.run("Collection([free, c.children[1]]).align_to(y=1)")
    assert errors(lines)
    assert console.value("free.x") == before, "the whole command is discarded"


def test_an_empty_collection_does_nothing(console):
    console.ok("Rect(x=0, y=0)")
    can_undo_before = console.state.get("can_undo")
    console.ok("scene.find(lambda e: False).align_to(x=1)")
    assert console.state.get("can_undo") == can_undo_before


def test_wrong_arguments_are_refused_like_on_an_element(console):
    console.ok("a = Rect(x=0, y=0)")
    assert errors(console.run("Collection([a]).align_to()"))
    assert errors(console.run('Collection([a]).align_to(x="left")'))
