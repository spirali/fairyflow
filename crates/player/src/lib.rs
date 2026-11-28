//! The native player (feature 014): plays a package with the editor's own evaluator and
//! renderer, with the editor's Next, Back and Back-again behavior, in one window or as a
//! projector and a presenter window. It needs no Python, project folder or system fonts.

mod app;
mod error;
pub mod paint;
pub mod player;
pub mod presenter;
pub mod talk;

pub use error::PlayerError;
pub use player::{Action, Key, Modifiers, Player};
pub use presenter::Role;
pub use talk::LoadedTalk;

use std::path::Path;
use winit::event_loop::EventLoop;

/// Reads a package and checks the scene and the segment of it to start at, both counted from 1,
/// opening no window.
pub fn load(path: &Path, scene: Option<i64>, segment: Option<i64>) -> Result<Player, PlayerError> {
    let bytes = std::fs::read(path).map_err(|error| PlayerError::Open {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    let talk = LoadedTalk::from_bytes(&bytes).map_err(|error| match error {
        PlayerError::Package(fairyflow_package::PackageError::NotAPackage) => {
            PlayerError::NotAPackage(path.to_path_buf())
        }
        other => other,
    })?;
    let count = talk.scenes().len();
    let got = scene.unwrap_or(1);
    let index = usize::try_from(got)
        .ok()
        .filter(|n| (1..=count).contains(n))
        .ok_or(PlayerError::SceneRange { count, got })?;
    let count = talk.scenes()[index - 1].segments().len();
    let got = segment.unwrap_or(1);
    let segment = usize::try_from(got)
        .ok()
        .filter(|n| (1..=count).contains(n))
        .ok_or(PlayerError::SegmentRange { count, got })?;
    let mut player = Player::new(talk, index - 1);
    player.start_at_segment(segment - 1);
    Ok(player)
}

/// Plays the package at `path` until the author quits. With `twin`, in a projector and a
/// presenter window. It starts at segment `segment` of scene `scene`, both counted from 1, or
/// at the first of each. It must be called on the main thread.
pub fn run(
    path: &Path,
    twin: bool,
    scene: Option<i64>,
    segment: Option<i64>,
) -> Result<(), PlayerError> {
    let player = load(path, scene, segment)?;
    let roles: &[Role] = if twin {
        &[Role::Projector, Role::Presenter]
    } else {
        &[Role::Single]
    };
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let event_loop = EventLoop::new().map_err(|error| PlayerError::Render(error.to_string()))?;
    let mut app = app::App::new(player, roles, name);
    event_loop
        .run_app(&mut app)
        .map_err(|error| PlayerError::Render(error.to_string()))?;
    app.failure.map_or(Ok(()), Err)
}
