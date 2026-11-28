#![allow(dead_code)]
//! Builds rows and columns with children born in later segments, without Python.

use fairyflow_core::{
    Color, Coord, Direction, Element, ElementId, ElementKind, Group, Lifetime, Op, Placement,
    Ratio, Rect, Segment, SegmentId,
};
use fairyflow_server::session::Session;

/// Adds segments until the scene has `count`.
pub fn segments(session: &mut Session, count: usize) {
    let scene = session.current_scene().clone();
    let have = session.document().scene(&scene).unwrap().segments().len();
    let ops = (have..count)
        .map(|index| Op::InsertSegment {
            scene: scene.clone(),
            index,
            segment: Segment::new(SegmentId::new(100 + index as u64), None),
        })
        .collect();
    session.commit_for_tests(ops).unwrap();
}

/// A row or column of 100×40 rectangles (IDs `item<N><i>` for `<prefix><N>`) at (100, 100), child `i` born in `born[i]`
/// (a segment position from 0, `None` for always).
pub fn run(
    session: &mut Session,
    id: &str,
    direction: Direction,
    gap: i32,
    reserve: bool,
    born: &[Option<usize>],
) {
    let scene_id = session.current_scene().clone();
    let scene = session.document().scene(&scene_id).unwrap().clone();
    let run_id = ElementId::parse(id).unwrap();
    let group = Group::run(direction, Ratio::ZERO, Coord::from_pixels(gap), reserve);
    let mut ops = vec![Op::InsertElement {
        scene: scene_id.clone(),
        parent: None,
        index: scene.elements().len(),
        element: Element::new(
            run_id.clone(),
            Placement::at(Coord::from_pixels(100), Coord::from_pixels(100)),
            ElementKind::Group(group),
        ),
    }];
    for (i, segment) in born.iter().enumerate() {
        // Children are `code<N><i>`: column1's are code11, code12, ….
        let child = ElementId::new("code", run_id.number() * 10 + i as u64 + 1);
        let rect = Rect::new(
            (Coord::from_pixels(100), Coord::from_pixels(40)),
            Color::from_rgba8(200, 100, 100, 255),
            None,
            Coord::ZERO,
        );
        ops.push(Op::InsertElement {
            scene: scene_id.clone(),
            parent: Some(run_id.clone()),
            index: i,
            element: Element::new(
                child.clone(),
                Placement::Auto { align: None },
                ElementKind::Rect(rect),
            ),
        });
        if let Some(index) = segment {
            ops.push(Op::SetLifetime {
                scene: scene_id.clone(),
                id: child,
                lifetime: Lifetime {
                    from: Some(scene.segments()[*index].id().clone()),
                    to: None,
                },
            });
        }
    }
    session.commit_for_tests(ops).unwrap();
}
