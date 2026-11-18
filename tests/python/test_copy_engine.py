"""The copy engine behind `add_item()` (feature 016): relations inside a copied subtree follow the
copy, including a pinned arrow's end."""


def test_add_item_remaps_an_arrow_end_inside_the_copied_subtree(console):
    console.ok("box = Rect(0, 0, 100, 50)")
    console.ok("arrow = Arrow((0, 200), box.right)")
    console.ok("pair = Group(box, arrow)")
    console.ok("col = Column(pair)")
    console.ok("item = col.add_item()")
    ids = [i.strip("'") for i in console.value("[c.id for c in item.children]").strip("[]").split(", ")]
    copy_box, copy_arrow = ids
    def gap(arrow, box):
        return round(float(console.value(f"{arrow}.end.x - {box}.right.x")), 3)

    assert gap("arrow", "box") == 0 and gap(copy_arrow, copy_box) == 0
    # Moving the copied box drags the copied arrow's end along. If the copy still ended at the
    # original box, the gap to its own box would open up.
    console.ok(f"{copy_box}.move(300, 0)")
    assert gap(copy_arrow, copy_box) == 0
    assert gap("arrow", "box") == 0
