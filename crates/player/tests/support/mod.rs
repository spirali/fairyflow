//! Packages exported from the fixture projects, using the export tests' helpers.

#![allow(dead_code)]

#[path = "../../../export/tests/support/mod.rs"]
pub mod fixtures;

use fairyflow_core::NoCalls;
use fairyflow_player::{LoadedTalk, Player};
pub use fixtures::{Project, Wave};

/// The talk fixture's package.
pub fn talk_package() -> (Project, Vec<u8>) {
    let project = Project::talk();
    let report = project.export_with(&NoCalls, &[]).unwrap();
    let bytes = std::fs::read(report.path).unwrap();
    (project, bytes)
}

/// The extras fixture's package, baked with the Rust `wave`.
pub fn extras_package() -> (Project, Vec<u8>) {
    let project = Project::extras();
    let report = project.export_with(&Wave::default(), &[]).unwrap();
    let bytes = std::fs::read(report.path).unwrap();
    (project, bytes)
}

/// The animated-component fixture's package (feature 023, US5): no Python, no generator.
pub fn animated_package() -> (Project, Vec<u8>) {
    let project = Project::new("export_animated");
    let report = project.export_with(&NoCalls, &[]).unwrap();
    let bytes = std::fs::read(report.path).unwrap();
    (project, bytes)
}

pub fn player() -> Player {
    let (_project, bytes) = talk_package();
    Player::new(LoadedTalk::from_bytes(&bytes).unwrap(), 0)
}
