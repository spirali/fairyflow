//! A crash at any step of a rename or delete leaves a project that opens.

use fairyflow_core::Op;
use fairyflow_project::{LoadedProject, open_or_create};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

const MANIFEST: &str = "schema_version = 9\nresolution = [1920, 1080]\nscenes = [\"a\", \"b\"]\n";

fn make(root: &Path) -> LoadedProject {
    fs::create_dir_all(root.join("scenes")).unwrap();
    fs::write(root.join("project.toml"), MANIFEST).unwrap();
    for name in ["a", "b"] {
        let text = format!(
            "{{\n  \"schema_version\": 9,\n  \"id\": \"id{name}\",\n  \"elements\": []\n}}\n"
        );
        fs::write(root.join(format!("scenes/{name}.json")), text).unwrap();
    }
    open_or_create(root).ok().unwrap()
}

/// Fails the `n`th step of a sync; returns whether any step failed.
fn crash_at(root: &Path, n: usize, change: &dyn Fn(&LoadedProject) -> Op) -> bool {
    let mut project = make(root);
    let op = change(&project);
    project.document.apply(op).unwrap();
    let mut seen = 0;
    let result = project
        .files
        .sync_with(&project.document, &HashSet::new(), &mut |_| {
            seen += 1;
            if seen == n + 1 {
                Err(io::Error::other("injected"))
            } else {
                Ok(())
            }
        });
    result.is_err()
}

fn check_every_step(change: &dyn Fn(&LoadedProject) -> Op) {
    for n in 0.. {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("talk");
        let crashed = crash_at(&root, n, change);
        let reopened = open_or_create(&root).expect("project still opens");
        assert!(!reopened.document.scenes().is_empty());
        if !crashed {
            assert!(n > 0, "the change had disk steps");
            return;
        }
    }
}

fn id_of(project: &LoadedProject, name: &str) -> fairyflow_core::SceneId {
    project
        .document
        .scenes()
        .iter()
        .find(|s| s.name() == name)
        .unwrap()
        .id()
        .clone()
}

#[test]
fn rename_survives_a_crash_at_every_step() {
    check_every_step(&|project| Op::RenameScene {
        id: id_of(project, "a"),
        name: "renamed".to_string(),
    });
}

#[test]
fn delete_survives_a_crash_at_every_step() {
    check_every_step(&|project| Op::RemoveScene {
        id: id_of(project, "a"),
    });
}

#[test]
fn a_completed_rename_moves_the_file_and_keeps_the_id() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut project = make(&root);
    let id = id_of(&project, "a");
    project
        .document
        .apply(Op::RenameScene {
            id: id.clone(),
            name: "renamed".to_string(),
        })
        .unwrap();
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    assert!(!root.join("scenes/a.json").exists());
    let reopened = open_or_create(&root).ok().unwrap();
    assert_eq!(id_of(&reopened, "renamed"), id);
}
