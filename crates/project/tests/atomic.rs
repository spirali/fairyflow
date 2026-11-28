use fairyflow_project::atomic::{WriteStep, temp_path, write_atomic, write_atomic_with};
use std::fs;
use std::io;

const STEPS: [WriteStep; 4] = [
    WriteStep::BeforeTemp,
    WriteStep::AfterTemp,
    WriteStep::AfterSync,
    WriteStep::AfterRename,
];

#[test]
fn a_failure_at_any_step_leaves_old_or_complete_content() {
    for step in STEPS {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.json");
        fs::write(&path, b"old").unwrap();
        let result = write_atomic_with(&path, b"new content", &mut |s| {
            if s == step {
                Err(io::Error::other("injected"))
            } else {
                Ok(())
            }
        });
        assert!(result.is_err());
        let content = fs::read(&path).unwrap();
        if step == WriteStep::AfterRename {
            assert_eq!(content, b"new content");
        } else {
            assert_eq!(content, b"old", "{step:?}");
        }
    }
}

#[test]
fn a_leftover_temporary_file_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file.json");
    fs::write(temp_path(&path), b"leftover from a crash").unwrap();
    write_atomic(&path, b"content").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"content");
    assert!(!temp_path(&path).exists());
}

#[test]
fn a_leftover_in_scenes_does_not_affect_loading() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    fairyflow_project::open_or_create(&root).ok().unwrap();
    fs::write(root.join("scenes/.scene-1.json.tmp"), b"half written").unwrap();
    assert!(fairyflow_project::open_or_create(&root).is_ok());
}
