//! The row/column overlay: outline, label, gap bars and reserved slots (FR-010 to FR-012, SC-006).

mod support;

use fairyflow_core::Direction;
use fairyflow_server::protocol::{ClientMessage, OverlayLayout, ServerMessage};
use fairyflow_server::session::Session;
use support::layout::{run, segments};
use support::*;

fn project() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

fn select(s: &mut Session, id: &str) {
    s.handle(ClientMessage::Select {
        ids: vec![id.to_string()],
    });
}

fn overlay(s: &mut Session) -> Option<OverlayLayout> {
    s.next_render();
    s.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::Geometry { overlay, seq, .. } => {
            s.handle(ClientMessage::FrameAck { seq });
            Some(overlay.and_then(|o| o.layout))
        }
        _ => None,
    })?
}

fn go(s: &mut Session, index: u32) {
    s.handle(ClientMessage::GoSegment { index });
}

#[test]
fn a_selected_column_shows_its_outline_label_and_gaps() {
    let (_dir, mut s) = project();
    run(
        &mut s,
        "column1",
        Direction::Column,
        24,
        true,
        &[None, None, None],
    );
    select(&mut s, "column1");
    let layout = overlay(&mut s).expect("an overlay");
    assert_eq!(layout.label, "column1 ↓ · gap 24");
    assert_eq!((layout.outline.x, layout.outline.y), (100.0, 100.0));
    assert_eq!(layout.gaps.len(), 2);
    // The first bar spans the gap under the first child, across the column.
    let bar = &layout.gaps[0];
    assert_eq!((bar.y, bar.h, bar.w), (140.0, 24.0, layout.outline.w));
    assert!(layout.reserved.is_empty());
    assert_eq!(
        layout.add_item,
        Some([100.0, 100.0 + 3.0 * 40.0 + 2.0 * 24.0 + 12.0])
    );
}

#[test]
fn a_row_says_so_and_its_bars_stand_upright() {
    let (_dir, mut s) = project();
    run(&mut s, "row1", Direction::Row, 10, true, &[None, None]);
    select(&mut s, "row1");
    let layout = overlay(&mut s).unwrap();
    assert_eq!(layout.label, "row1 → · gap 10");
    assert_eq!((layout.gaps[0].x, layout.gaps[0].w), (200.0, 10.0));
}

#[test]
fn a_selected_child_shows_its_columns_overlay() {
    let (_dir, mut s) = project();
    run(
        &mut s,
        "column1",
        Direction::Column,
        24,
        true,
        &[None, None],
    );
    select(&mut s, "code12");
    assert_eq!(overlay(&mut s).unwrap().id, "column1");
}

#[test]
fn every_child_not_alive_has_a_reserved_slot_in_every_segment() {
    let (_dir, mut s) = project();
    segments(&mut s, 6);
    let born = [None, None, Some(2), Some(3), Some(4), Some(5)];
    run(&mut s, "column1", Direction::Column, 24, true, &born);
    select(&mut s, "column1");
    for segment in 0..6u32 {
        go(&mut s, segment);
        let layout = overlay(&mut s).unwrap();
        let expected: Vec<String> = born
            .iter()
            .filter_map(|b| b.filter(|b| *b > segment as usize))
            .map(|b| format!("reserved · born seg {}", b + 1))
            .collect();
        let labels: Vec<String> = layout.reserved.iter().map(|r| r.label.clone()).collect();
        assert_eq!(labels, expected, "segment {}", segment + 1);
    }
}

#[test]
fn without_reserve_there_are_no_slots_and_the_column_fits_the_living() {
    let (_dir, mut s) = project();
    segments(&mut s, 3);
    run(
        &mut s,
        "column1",
        Direction::Column,
        24,
        false,
        &[None, Some(2)],
    );
    select(&mut s, "column1");
    let layout = overlay(&mut s).unwrap();
    assert!(layout.reserved.is_empty());
    assert!(layout.gaps.is_empty());
    assert_eq!(layout.outline.h, 40.0);
}

#[test]
fn nothing_shows_without_a_row_or_column_in_focus() {
    let (_dir, mut s) = project();
    draw(&mut s, 100.0, 100.0);
    select(&mut s, "rect1");
    assert!(overlay(&mut s).is_none());
}

// ---- Empty row and column placeholders (feature 018) -----------------------------------------

use fairyflow_core::{Coord, Element, ElementId, ElementKind, Group, Op, Placement, Ratio};
use fairyflow_server::protocol::ElementBounds;

fn empty_column(s: &mut Session, id: &str, at: (i32, i32)) {
    let scene = s.current_scene().clone();
    let group = Group::run(Direction::Column, Ratio::ZERO, Coord::ZERO, true);
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index: s
            .document()
            .scene(s.current_scene())
            .unwrap()
            .elements()
            .len(),
        element: Element::new(
            ElementId::parse(id).unwrap(),
            Placement::at(Coord::from_pixels(at.0), Coord::from_pixels(at.1)),
            ElementKind::Group(group),
        ),
    }])
    .unwrap();
}

fn geometry(s: &mut Session) -> (Vec<ElementBounds>, Vec<ElementBounds>) {
    s.next_render();
    s.take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::Geometry {
                seq,
                overlay,
                bounds,
                ..
            } => {
                s.handle(ClientMessage::FrameAck { seq });
                Some((overlay.map(|o| o.placeholders).unwrap_or_default(), bounds))
            }
            _ => None,
        })
        .expect("a geometry message")
}

fn hit(s: &mut Session, x: f64, y: f64) -> Option<String> {
    s.handle(ClientMessage::HitTest { x, y });
    s.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::HitResult { id, .. } => Some(id),
        _ => None,
    })?
}

#[test]
fn an_empty_column_gets_a_placeholder_until_it_has_an_item() {
    let (_dir, mut s) = project();
    empty_column(&mut s, "column1", (900, 500));
    let (placeholders, _) = geometry(&mut s);
    let [p] = placeholders.as_slice() else {
        panic!("one placeholder, got {placeholders:?}");
    };
    assert_eq!((p.id.as_str(), p.w, p.h), ("column1", 160.0, 90.0));
    // Centered on the run's own anchor.
    let resolved_center = (p.x + p.w / 2.0, p.y + p.h / 2.0);
    assert!(resolved_center.0 >= 900.0 - 1.0 && resolved_center.1 >= 500.0 - 1.0);

    // A child removes the placeholder.
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: Some(ElementId::parse("column1").unwrap()),
        index: 0,
        element: Element::new(
            ElementId::parse("code11").unwrap(),
            Placement::Auto { align: None },
            ElementKind::Rect(fairyflow_core::Rect::new(
                (Coord::from_pixels(100), Coord::from_pixels(40)),
                fairyflow_core::Color::from_rgba8(1, 2, 3, 255),
                None,
                Coord::ZERO,
            )),
        ),
    }])
    .unwrap();
    assert!(geometry(&mut s).0.is_empty());
    s.handle(ClientMessage::Undo);
    assert_eq!(geometry(&mut s).0.len(), 1);
}

#[test]
fn a_click_inside_a_placeholder_selects_the_run_even_over_other_content() {
    let (_dir, mut s) = project();
    draw(&mut s, 900.0, 500.0);
    empty_column(&mut s, "column1", (900, 500));
    let (placeholders, _) = geometry(&mut s);
    let p = placeholders[0].clone();
    let (cx, cy) = (p.x + p.w / 2.0, p.y + p.h / 2.0);
    assert_eq!(hit(&mut s, cx, cy).as_deref(), Some("column1"));
    // Drawing selected the rectangle, whose resize handle lies on this spot: a press on a
    // handle resizes (feature 022). Start from nothing selected, as a click on empty slide does.
    s.handle(ClientMessage::Select { ids: Vec::new() });
    // A press with the select tool selects the run, and its bounds are the placeholder box.
    down(
        &mut s,
        cx,
        cy,
        fairyflow_server::protocol::Tool::Select,
        false,
    );
    s.handle(ClientMessage::PointerUp {
        x: cx,
        y: cy,
        snap: false,
        constrain: false,
        alt: false,
    });
    let (_, bounds) = geometry(&mut s);
    let [b] = bounds.as_slice() else {
        panic!("one selected box, got {bounds:?}");
    };
    assert_eq!(b.id, "column1");
    assert_eq!((b.x, b.y, b.w, b.h), (p.x, p.y, p.w, p.h));
}

#[test]
fn an_empty_column_has_no_add_item_button() {
    let (_dir, mut s) = project();
    empty_column(&mut s, "column1", (900, 500));
    select(&mut s, "column1");
    assert_eq!(overlay(&mut s).expect("an overlay").add_item, None);
}
