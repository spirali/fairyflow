//! SC-003: the present window shows each moment exactly as the editor canvas does,
//! including a missing image, and without the editor's overlays.

mod support;

use fairyflow_core::model::Image;
use fairyflow_core::{
    Ease, Element, ElementId, ElementKind, Key, Op, Placement, Property, Ratio, Segment, SegmentId,
    Value,
};
use fairyflow_server::present_protocol::{PresentClientMessage, PresentStart};
use fairyflow_server::protocol::ClientMessage;
use fairyflow_server::render_worker::render_frame;
use fairyflow_server::session::Session;
use support::{draw, eid, session_at};

fn key(segment: u64, at: u32, value: f64) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::EaseInOut,
    }
}

/// A rect moving and fading over two segments, and an image whose file is missing.
fn animated() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(dir.path());
    draw(&mut session, 100.0, 100.0);
    let scene = session.current_scene().clone();
    let first = session.document().scene(&scene).unwrap().segments()[0]
        .id()
        .clone();
    session
        .commit_for_tests(vec![
            Op::RenameCue {
                scene: scene.clone(),
                id: first.clone(),
                name: None,
            },
            Op::InsertSegment {
                scene: scene.clone(),
                index: 1,
                segment: Segment::new(SegmentId::new(90), None),
            },
        ])
        .unwrap();
    let second = SegmentId::new(90);
    let keys = |property, values: [f64; 4]| Op::SetTrack {
        scene: scene.clone(),
        id: ElementId::new("rect", 1),
        property,
        track: vec![
            Key {
                seg: first.clone(),
                ..key(0, 0, values[0])
            },
            Key {
                seg: first.clone(),
                ..key(0, 800, values[1])
            },
            Key {
                seg: second.clone(),
                ..key(0, 0, values[2])
            },
            Key {
                seg: second.clone(),
                ..key(0, 600, values[3])
            },
        ],
    };
    session
        .commit_for_tests(vec![
            keys(Property::X, [100.0, 900.0, 900.0, 300.0]),
            keys(Property::Opacity, [1.0, 0.4, 0.4, 1.0]),
            // A keyed size (feature 024, SC-009): the editor and the present window agree on it.
            keys(Property::W, [100.0, 300.0, 300.0, 150.0]),
            Op::InsertElement {
                scene: scene.clone(),
                parent: None,
                index: 1,
                element: Element::new(
                    ElementId::new("img", 1),
                    Placement::at(
                        fairyflow_core::Coord::from_pixels(1200),
                        fairyflow_core::Coord::from_pixels(500),
                    ),
                    ElementKind::Image(Image::new(
                        "assets/missing.png",
                        Some(fairyflow_core::Coord::from_pixels(300)),
                        None,
                    )),
                ),
            },
        ])
        .unwrap();
    session.take_outbound();
    (dir, session)
}

fn full_frame(job: Option<fairyflow_server::render_worker::RenderJob>) -> (u32, Vec<u8>) {
    let mut job = job.expect("a frame is wanted");
    job.regions = None;
    // The pixels, without the header (which carries the sequence number).
    let pixels = render_frame(&job)
        .into_iter()
        .flat_map(|part| part[24..].to_vec())
        .collect();
    (job.seq, pixels)
}

/// Makes the editor want a whole new frame, as a window resize does.
fn want_editor_frame(session: &mut Session) {
    for width in [961.0, 960.0] {
        session.handle(ClientMessage::Viewport {
            width,
            height: 540.0,
            dpr: 1.0,
        });
    }
}

#[test]
fn present_frames_equal_editor_frames_at_every_cue() {
    let (_dir, mut session) = animated();
    let scene = session.current_scene().clone();
    let segments: Vec<(String, u32)> = {
        let s = session.document().scene(&scene).unwrap();
        s.segments()
            .iter()
            .zip(s.durations())
            .map(|(seg, d)| (seg.id().to_string(), d))
            .collect()
    };
    session.present_connected();
    session.handle_present(PresentClientMessage::Viewport {
        width: 960.0,
        height: 540.0,
        dpr: 1.0,
    });
    for (index, (segment, duration)) in segments.iter().enumerate() {
        for ms in [0, *duration / 2, *duration] {
            // The present window, from the editor's segment.
            session.handle(ClientMessage::Seek {
                segment: segment.clone(),
                ms: f64::from(ms),
            });
            session.handle(ClientMessage::Present {
                from: PresentStart::Segment,
            });
            {
                let (present, document) = session.present_mut();
                let now = std::time::Instant::now();
                if ms > 0 {
                    present.next(document, now);
                    present.tick(
                        document,
                        now + std::time::Duration::from_millis(u64::from(ms) + 5),
                    );
                    // Playing stops at the cue; a mid-segment moment is reached by seeking there.
                }
            }
            let (_, at_index, at_ms) = session
                .present()
                .moment()
                .map(|(s, i, m)| (s.clone(), i, m))
                .unwrap();
            // It starts at the stop before the segment: the end of the previous one, if any.
            let expected = match index.checked_sub(1) {
                Some(previous) if ms == 0 => (previous, segments[previous].1),
                _ => (index, ms),
            };
            assert_eq!(at_index, expected.0);
            if ms == 0 || ms == *duration {
                assert_eq!(at_ms, f64::from(expected.1));
                // The editor at the same moment, with an element selected so overlays exist.
                session.handle(ClientMessage::Select {
                    ids: vec![eid("rect1")],
                });
                session.handle(ClientMessage::Seek {
                    segment: segments[at_index].0.clone(),
                    ms: at_ms,
                });
                want_editor_frame(&mut session);
                session.take_outbound();
                let (seq, editor) = full_frame(session.next_render());
                session.handle(ClientMessage::FrameAck { seq });

                let (seq, present) = full_frame(session.next_present_render());
                assert_eq!(editor.len(), present.len());
                assert!(editor == present, "segment {index} at {ms} ms differs");
                session.handle_present(PresentClientMessage::FrameAck { seq });
            }
            let _ = session.take_present_outbound();
        }
    }
}
