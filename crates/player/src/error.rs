//! Why the player cannot start or go on.

use fairyflow_package::PackageError;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlayerError {
    #[error("cannot open {}: {message}", path.display())]
    Open { path: PathBuf, message: String },
    #[error("{} is not a valid package", .0.display())]
    NotAPackage(PathBuf),
    /// The package is invalid, damaged or of another version.
    #[error(transparent)]
    Package(#[from] PackageError),
    #[error("--scene must be 1 to {count}, got {got}")]
    SceneRange { count: usize, got: i64 },
    #[error("--segment must be 1 to {count}, got {got}")]
    SegmentRange { count: usize, got: i64 },
    /// A window could not be opened or drawn to.
    #[error("cannot show the talk: {0}")]
    Render(String),
}

impl PlayerError {
    /// The exit code of a player that ends with this error: 2 when it never started, because
    /// of its arguments or the package, and 1 when showing the talk failed.
    pub fn exit_code(&self) -> i32 {
        match self {
            PlayerError::Render(_) => 1,
            _ => 2,
        }
    }
}
