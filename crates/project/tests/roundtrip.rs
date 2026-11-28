//! Saving an unchanged project rewrites every file byte for byte (feature 024, SC-006). Run
//! after every stage of a refactoring: a change here means a cleanup changed the file format.
//! `tests/fixtures/content/sample_project` is not checked: its scene is hand-written, with keys
//! in a different order than the writer uses, so it was never byte-stable.

use fairyflow_project::open_or_create;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every file under `root`, by relative path, with its bytes.
fn files(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_path_buf();
                out.push((relative, fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn copy(from: &Path, to: &Path) {
    for (relative, bytes) in files(from) {
        let target = to.join(relative);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
}

fn assert_round_trip(project: &str) {
    let source = repo().join(project);
    let dir = tempfile::tempdir().unwrap();
    copy(&source, dir.path());
    let before = files(dir.path());
    let mut loaded =
        open_or_create(dir.path()).unwrap_or_else(|e| panic!("{project} opens: {e:?}"));
    let all: HashSet<_> = loaded
        .document
        .scenes()
        .iter()
        .map(|s| s.id().clone())
        .collect();
    loaded.files.sync(&loaded.document, &all).unwrap();
    let after = files(dir.path());
    for ((path, old), (_, new)) in before.iter().zip(&after) {
        if old != new {
            let (old, new) = (String::from_utf8_lossy(old), String::from_utf8_lossy(new));
            let line = old
                .lines()
                .zip(new.lines())
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| old.lines().count().min(new.lines().count()));
            panic!(
                "{project}: {} changed on save, first at line {}:\n  was: {:?}\n  now: {:?}",
                path.display(),
                line + 1,
                old.lines().nth(line),
                new.lines().nth(line)
            );
        }
    }
    assert_eq!(
        before.iter().map(|(p, _)| p).collect::<Vec<_>>(),
        after.iter().map(|(p, _)| p).collect::<Vec<_>>(),
        "{project}: saving added or removed files"
    );
}

#[test]
fn example_project_saves_byte_identical() {
    assert_round_trip("docs/example-project");
}

#[test]
fn roundtrip_project_saves_byte_identical() {
    assert_round_trip("tests/fixtures/roundtrip_project");
}
