//! Files dropped or imported into `assets/` (research R-07, FR-006a, FR-006b).

mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use fairyflow_core::ElementKind;
use fairyflow_server::assets::{self, ImportResult};
use fairyflow_server::protocol::{ClientMessage, ServerMessage};
use fairyflow_server::ws::{ConnectionGate, Event};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use support::*;
use tower::ServiceExt;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn png() -> Vec<u8> {
    fs::read(fixtures().join("content/gradient.png")).unwrap()
}

fn import(s: &mut fairyflow_server::session::Session, name: &str, bytes: Vec<u8>) -> ImportResult {
    let result = Arc::new(std::sync::Mutex::new(None));
    let slot = result.clone();
    s.import_file(name.into(), bytes, move |r| *slot.lock().unwrap() = Some(r));
    for job in s.take_background_jobs() {
        job();
    }
    result.lock().unwrap().take().unwrap()
}

fn copied(result: ImportResult) -> String {
    match result {
        ImportResult::Copied { path, .. } => path,
        ImportResult::Refused { error } => panic!("refused: {error}"),
    }
}

#[test]
fn taken_names_get_the_lowest_free_number_from_two() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut s = session_at(&root);
    assert_eq!(copied(import(&mut s, "logo.png", png())), "assets/logo.png");
    assert_eq!(
        copied(import(&mut s, "logo.png", png())),
        "assets/logo2.png"
    );
    fs::remove_file(root.join("assets/logo.png")).unwrap();
    // The lowest free number from 2 comes after the plain name is taken again.
    fs::write(root.join("assets/logo.png"), b"kept").unwrap();
    assert_eq!(
        copied(import(&mut s, "logo.png", png())),
        "assets/logo3.png"
    );
    assert_eq!(
        fs::read(root.join("assets/logo.png")).unwrap(),
        b"kept",
        "never overwritten"
    );
}

#[test]
fn unreadable_files_are_refused_and_nothing_is_left() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut s = session_at(&root);
    let ImportResult::Refused { error } = import(&mut s, "notes.txt", b"hello".to_vec()) else {
        panic!("a text file is refused");
    };
    assert_eq!(error, "notes.txt is not an image the editor can read");
    let ImportResult::Refused { .. } = import(&mut s, "fake.png", b"not a png".to_vec()) else {
        panic!("a broken image is refused");
    };
    let left: Vec<_> = fs::read_dir(root.join("assets"))
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn files_over_50_mb_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session_at(&dir.path().join("talk"));
    let big = vec![0u8; assets::MAX_IMPORT_BYTES + 1];
    let ImportResult::Refused { error } = import(&mut s, "huge.png", big) else {
        panic!("too large");
    };
    assert!(error.contains("50 MB") && error.contains("path"));
}

#[test]
fn placed_images_go_side_by_side_as_one_step_and_undo_keeps_the_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut s = session_at(&root);
    let a = copied(import(&mut s, "a.png", png()));
    let b = copied(import(&mut s, "b.png", png()));
    s.take_outbound();
    s.handle(ClientMessage::PlaceImages {
        paths: vec![a.clone(), b.clone()],
        x: 100.0,
        y: 200.0,
    });
    let out = s.take_outbound();
    assert_eq!(element_ids(&s), ["img1", "img2"]);
    let echo = out
        .iter()
        .find_map(|m| match m {
            ServerMessage::ConsoleLine { text, .. } => Some(text.clone()),
            _ => None,
        })
        .unwrap();
    let scene = s.document().scene(s.current_scene()).unwrap();
    let ElementKind::Image(_) = scene.elements()[0].kind() else {
        panic!("an image");
    };
    assert_eq!(rect_position(&s, "img1"), (100.0, 200.0));
    let second = rect_position(&s, "img2");
    assert!(second.0 > 100.0 + 20.0 && second.1 == 200.0, "{second:?}");
    assert_eq!(echo.lines().count(), 2);
    assert!(echo.starts_with("Image(\"assets/a.png\", x=100, y=200)"));
    s.handle(ClientMessage::Undo);
    assert!(element_ids(&s).is_empty(), "one undo step");
    assert!(
        root.join(&a).exists() && root.join(&b).exists(),
        "files stay (FR-006b)"
    );
}

/// The route as the server mounts it, with a stand-in session answering uploads.
async fn post(
    secret: &str,
    origin: &str,
    name: &str,
    body: Vec<u8>,
    root: PathBuf,
) -> (StatusCode, String) {
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let gate = Arc::new(ConnectionGate {
        secret: "s3cret".into(),
        origin: "http://127.0.0.1:1".into(),
        events,
        next_connection: Default::default(),
    });
    tokio::spawn(async move {
        let mut session = session_at(&root);
        while let Some(event) = received.recv().await {
            if let Event::Import { name, bytes, reply } = event {
                session.import_file(name, bytes, move |r| {
                    let _ = reply.send(r);
                });
                for job in session.take_background_jobs() {
                    job();
                }
            }
        }
    });
    let router = axum::Router::new()
        .route(
            "/import",
            axum::routing::post(fairyflow_server::import::upload).layer(
                axum::extract::DefaultBodyLimit::max(fairyflow_server::import::BODY_LIMIT),
            ),
        )
        .with_state(gate);
    let request = Request::post(format!("/import?secret={secret}&name={name}"))
        .header("origin", origin)
        .body(Body::from(body))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn the_route_checks_secret_origin_and_size() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let origin = "http://127.0.0.1:1";
    assert_eq!(
        post("wrong", origin, "a.png", png(), root.clone()).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        post("s3cret", "http://evil", "a.png", png(), root.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, body) = post("s3cret", origin, "a.png", png(), root.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"path\":\"assets/a.png\""), "{body}");
    let big = vec![0u8; assets::MAX_IMPORT_BYTES + 1];
    assert_eq!(
        post("s3cret", origin, "big.png", big, root).await.0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
}
