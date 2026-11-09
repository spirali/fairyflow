use ff2_core::format::{parse_scene, write_scene};
use ff2_core::{Color, Coord, Element, ElementId, ElementKind, Op, Rect, Scene, SceneId, Stroke};

const CONTRACT_EXAMPLE: &str = r##"{
  "schema_version": 1,
  "id": "k3v9q2xa",
  "elements": [
    {
      "id": "rect1",
      "kind": "rect",
      "x": 120.5,
      "y": 80,
      "w": 400,
      "h": 200,
      "fill": "#968ae0ff",
      "corner_radius": 8
    },
    {
      "id": "rect2",
      "name": "title_box",
      "kind": "rect",
      "x": 560,
      "y": 80,
      "w": 400,
      "h": 200,
      "fill": "#968ae0ff",
      "stroke": {
        "color": "#e7e5feff",
        "width": 2
      },
      "corner_radius": 0
    }
  ]
}
"##;

#[test]
fn contract_example_round_trips_byte_for_byte() {
    let scene = parse_scene("intro", CONTRACT_EXAMPLE).unwrap();
    assert_eq!(write_scene(&scene), CONTRACT_EXAMPLE);
}

#[test]
fn built_scene_snapshot() {
    let rect = Rect::new(
        (Coord::from_hundredths(1), Coord::from_hundredths(-1050)),
        (Coord::from_pixels(10), Coord::from_pixels(20)),
        Color::parse("#ABCDEF").unwrap(),
        Some(Stroke {
            color: Color::parse("red").unwrap(),
            width: Coord::from_hundredths(150),
        }),
        Coord::ZERO,
    );
    let scene = Scene::new(
        SceneId::parse("abc").unwrap(),
        "demo".to_string(),
        vec![Element::new(
            ElementId::new("rect", 7),
            ElementKind::Rect(rect),
        )],
    );
    insta::assert_snapshot!(write_scene(&scene));
}

#[test]
fn empty_scene_snapshot() {
    let scene = Scene::new(
        SceneId::parse("abc").unwrap(),
        "empty".to_string(),
        Vec::new(),
    );
    insta::assert_snapshot!(write_scene(&scene));
}

#[test]
fn duplicate_ids_are_rejected() {
    let text = CONTRACT_EXAMPLE.replace("rect2", "rect1");
    assert!(parse_scene("intro", &text).is_err());
}

#[test]
fn name_equal_to_another_id_is_rejected() {
    let text = CONTRACT_EXAMPLE.replace("title_box", "rect1");
    assert!(parse_scene("intro", &text).is_err());
}

#[test]
fn zero_width_rectangle_is_rejected() {
    let text = CONTRACT_EXAMPLE.replace("\"w\": 400", "\"w\": 0");
    assert!(parse_scene("intro", &text).is_err());
}

#[test]
fn op_type_is_usable_from_outside() {
    fn assert_clone<T: Clone>() {}
    assert_clone::<Op>();
}
