//! The row/column overlay: outline, label, gap bars and reserved slots (FR-010 to FR-012, SC-006).

mod support;

use ff2_core::Direction;
use ff2_server::protocol::{ClientMessage, OverlayLayout, ServerMessage};
use ff2_server::session::Session;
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
        [100.0, 100.0 + 3.0 * 40.0 + 2.0 * 24.0 + 12.0]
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
    select(&mut s, "item12");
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
