use fairyflow_core::SceneId;
use fairyflow_project::history::{append, copy, read};
use fairyflow_project::open_or_create;
use std::fs;

fn scene(id: &str) -> SceneId {
    SceneId::parse(id).unwrap()
}

#[test]
fn entries_come_back_oldest_first() {
    let dir = tempfile::tempdir().unwrap();
    append(dir.path(), &scene("a"), "first", 1).unwrap();
    append(dir.path(), &scene("a"), "second\nline", 2).unwrap();
    let history = read(dir.path(), &scene("a")).unwrap();
    let texts: Vec<_> = history.entries.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, ["first", "second\nline"]);
    assert_eq!(history.entries[1].t, 2);
}

#[test]
fn consecutive_duplicates_collapse() {
    let dir = tempfile::tempdir().unwrap();
    for text in ["a", "a", "b", "a"] {
        append(dir.path(), &scene("s"), text, 1).unwrap();
    }
    let history = read(dir.path(), &scene("s")).unwrap();
    assert_eq!(history.entries.len(), 3);
}

#[test]
fn only_the_latest_ten_thousand_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".history/s.jsonl");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lines: String = (0..11_000)
        .map(|i| format!("{{\"t\":1,\"text\":\"c{i}\"}}\n"))
        .collect();
    fs::write(&path, lines).unwrap();
    append(dir.path(), &scene("s"), "newest", 2).unwrap();
    let history = read(dir.path(), &scene("s")).unwrap();
    assert_eq!(history.entries.len(), 10_000);
    assert_eq!(history.entries.last().unwrap().text, "newest");
    assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 10_000);
}

#[test]
fn damaged_lines_are_skipped_and_counted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".history/s.jsonl");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        "{\"t\":1,\"text\":\"good\"}\nnot json\n{\"t\":\"x\"}\n",
    )
    .unwrap();
    let history = read(dir.path(), &scene("s")).unwrap();
    assert_eq!(history.entries.len(), 1);
    assert_eq!(history.skipped, 2);
}

#[test]
fn a_missing_history_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let history = read(dir.path(), &scene("none")).unwrap();
    assert!(history.entries.is_empty());
}

#[test]
fn copy_gives_the_new_scene_the_same_entries() {
    let dir = tempfile::tempdir().unwrap();
    append(dir.path(), &scene("a"), "x", 1).unwrap();
    copy(dir.path(), &scene("a"), &scene("b")).unwrap();
    assert_eq!(read(dir.path(), &scene("b")).unwrap().entries.len(), 1);
    copy(dir.path(), &scene("empty"), &scene("c")).unwrap();
    assert!(!dir.path().join(".history/c.jsonl").exists());
}

#[test]
fn history_files_do_not_affect_loading() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let before = open_or_create(&root).ok().unwrap().document;
    append(&root, before.scenes()[0].id(), "cmd", 1).unwrap();
    let after = open_or_create(&root).ok().unwrap().document;
    assert_eq!(before, after);
}
