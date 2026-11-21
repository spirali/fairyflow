"""Images (User Story 5)."""

import shutil
import zipfile
from pathlib import Path

from conftest import read_scene, wait_saved

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures" / "content"


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def place(editor, name):
    assets = editor.project / "assets"
    assets.mkdir(exist_ok=True)
    shutil.copy(FIXTURES / name, assets / name)
    return f"assets/{name}"


def test_each_format_uses_its_native_size(console, editor):
    console.ok(f'p = Image("{place(editor, "gradient.png")}")')
    assert (console.value("p.w"), console.value("p.h")) == ("64", "48")
    console.ok(f'v = Image("{place(editor, "shape.svg")}")')
    assert (console.value("v.w"), console.value("v.h")) == ("100", "50")
    console.ok(f'k = Image("{place(editor, "drawing.kra")}")')
    assert float(console.value("k.w")) > 0


def test_a_requested_size_is_used(console, editor):
    console.ok(f'p = Image("{place(editor, "gradient.png")}", w=128, h=20)')
    assert (console.value("p.w"), console.value("p.h")) == ("128", "20")


def test_one_side_keeps_the_aspect(console, editor):
    console.ok(f'p = Image("{place(editor, "gradient.png")}", w=128)')
    assert console.value("p.h") == "96"


def test_a_file_outside_the_project_is_not_copied(console, editor, tmp_path):
    outside = tmp_path / "elsewhere.png"
    shutil.copy(FIXTURES / "gradient.png", outside)
    console.ok(f'p = Image("{outside}")')
    assert console.value("p.w") == "64"
    wait_saved()
    assert read_scene(editor.project, "scene-1")["elements"][0]["path"] == str(outside)
    assert not (editor.project / "elsewhere.png").exists()


def test_a_missing_file_gets_a_placeholder_and_a_warning(console):
    console.send(type="viewport", width=960, height=540, dpr=1)
    console.wait_for("geometry")
    console.ok('p = Image("assets/gone.png")')
    assert (console.value("p.w"), console.value("p.h")) == ("400", "300")
    console.wait_for_notice("gone.png")


def test_a_krita_autosave_is_unreadable_with_its_reason(console, editor):
    broken = editor.project / "auto.kra"
    with zipfile.ZipFile(broken, "w") as archive:
        archive.writestr("mimetype", "application/x-krita")
    console.send(type="viewport", width=960, height=540, dpr=1)
    console.wait_for("geometry")
    console.ok('Image("auto.kra")')
    assert "merged" in console.wait_for_notice("auto.kra")


def test_typing_image_previews_nothing(console):
    console.messages.clear()
    console.send(type="console_preview", text='Image("x.png")')
    assert console.wait_for("console_preview")["bounds"] == []
    assert console.state["tree"] == []


def test_an_image_keeps_its_proportions_unless_stretched(console, editor):
    console.ok(f'p = Image("{place(editor, "gradient.png")}", w=100, h=300)')
    assert console.value("p.stretch") == "False"
    console.ok("p.stretch = True")
    assert console.value("p.stretch") == "True"
    wait_saved()
    assert read_scene(editor.project, "scene-1")["elements"][0]["stretch"] is True
    console.ok("p.stretch = False")
    assert console.value("p.stretch") == "False"
    wait_saved()
    assert "stretch" not in read_scene(editor.project, "scene-1")["elements"][0]


def test_stretch_takes_a_bool_and_only_on_images(console, editor):
    console.ok(f'p = Image("{place(editor, "gradient.png")}", w=100, h=300)')
    assert errors(console.run('p.stretch = "yes"'))
    assert console.value("p.stretch") == "False"
    console.ok("r = Rect(w=10, h=10)")
    assert errors(console.run("r.stretch"))


def test_stretch_is_one_undo_step_and_assigning_the_same_value_is_none(console, editor):
    console.ok(f'p = Image("{place(editor, "gradient.png")}", w=100, h=300)')
    console.ok("p.stretch = True")
    console.ok("p.stretch = True")
    console.ok("undo()")
    assert console.value("p.stretch") == "False"


def test_none_makes_a_size_automatic_and_undo_restores_it(console, editor):
    console.ok(f'p = Image("{place(editor, "gradient.png")}", w=300, h=100)')
    console.ok("p.w = None")
    # Native proportions are 64:48, so an automatic width follows the height.
    assert abs(float(console.value("p.w")) - 100 * 64 / 48) < 1e-3
    wait_saved()
    element = read_scene(editor.project, "scene-1")["elements"][0]
    assert "w" not in element and element["h"] == 100
    console.ok("undo()")
    assert console.value("p.w") == "300"


def test_an_image_placed_without_a_box_has_no_stored_size(console, editor):
    console.ok(f'p = Image("{place(editor, "gradient.png")}")')
    wait_saved()
    element = read_scene(editor.project, "scene-1")["elements"][0]
    assert "w" not in element and "h" not in element
