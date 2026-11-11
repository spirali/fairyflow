"""Cells: whole-text runs, and results only through print."""

import time

from conftest import wait_saved


def kinds(lines, kind):
    return [line["text"] for line in lines if line["kind"] == kind]


def history(console):
    console.send(type="console_history")
    return console.wait_for("console_history")["entries"]


def finished(console):
    return [m["ok"] for m in console.messages if m["type"] == "console_finished"]


def test_twenty_statements_run_together_and_undo_once(console):
    cell = "\n".join(f"Rect(x={i * 90}, y=10, w=50, h=50)" for i in range(20))
    console.ok(cell)
    assert len(console.state["tree"]) == 20
    console.send(type="undo")
    while console.state["tree"]:
        console._next(5)


def test_several_statements_on_several_lines(console):
    console.ok("a = 2\nb = 3\nRect(x=a, y=b, w=10, h=10)")
    assert console.value("rect1.y") == "3"


def test_a_syntax_error_reports_and_changes_nothing(editor, console):
    console.ok("Rect(0, 0)")
    wait_saved()
    before = (editor.project / "scenes/scene-1.json").read_bytes()
    lines = console.run("rect1.x = 5\nthis is ( not python")
    assert "SyntaxError" in kinds(lines, "error")[0]
    assert finished(console) == [False]
    assert console.value("rect1.x") == "0"
    wait_saved()
    assert (editor.project / "scenes/scene-1.json").read_bytes() == before


def test_an_unfinished_block_is_an_error(console):
    lines = console.run("for i in range(3):")
    assert kinds(lines, "error")
    assert finished(console) == [False]


def test_a_successful_run_reports_it(console):
    console.ok("a = 1")
    assert finished(console) == [True]


def test_a_failed_run_reports_it(console):
    console.run("1 / 0")
    assert finished(console) == [False]


def test_a_bare_final_expression_shows_no_value(console):
    lines = console.run("40 + 2")
    assert kinds(lines, "result") == []
    assert kinds(lines, "output") == []
    assert kinds(lines, "error") == []


def test_every_printed_value_appears_in_order(console):
    lines = console.ok("print(1)\nprint('two')\nprint(3)")
    assert kinds(lines, "output") == ["1\ntwo\n3"]


def test_output_comes_before_the_summary(console):
    console.ok("Rect()")
    console.messages.clear()
    lines = console.ok("print('before')\nrect1.move(1, 0)")
    assert [line["kind"] for line in lines] == ["command", "output", "result"]
    assert kinds(lines, "result") == ["✓ moved 1 element"]


def test_an_error_follows_output_printed_before_it(console):
    lines = console.run("print('first')\n1 / 0")
    assert [line["kind"] for line in lines] == ["command", "output", "error"]


def test_a_cell_with_no_effect_shows_no_result_line(console):
    lines = console.ok("x = 1")
    assert [line["kind"] for line in lines] == ["command"]


def test_a_multi_line_cell_is_one_history_entry(console):
    cell = "first = 1\nsecond = 2"
    console.ok(cell)
    assert history(console) == [cell]


def test_running_the_same_cell_repeatedly_stores_it_once(console):
    console.ok("a = 1")
    time.sleep(0.05)
    console.ok("a = 1")
    assert history(console) == ["a = 1"]
