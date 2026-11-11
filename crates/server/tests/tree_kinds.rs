//! Feature 011: the element tree calls groups rows, columns or groups, never stacks (FR-004a).

mod support;

use ff2_server::protocol::{ServerMessage, TreeRow};
use std::fs;
use std::path::Path;
use support::*;

fn copy_fixture(target: &Path) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/schema3-stacks");
    fs::create_dir_all(target.join("scenes")).unwrap();
    fs::copy(source.join("project.toml"), target.join("project.toml")).unwrap();
    fs::copy(
        source.join("scenes/scene-1.json"),
        target.join("scenes/scene-1.json"),
    )
    .unwrap();
}

fn kinds(rows: &[TreeRow], out: &mut Vec<(String, String)>) {
    for row in rows {
        out.push((row.id.clone(), row.kind.clone()));
        kinds(&row.children, out);
    }
}

#[test]
fn migrated_stacks_show_as_rows_and_columns_and_keep_their_ids() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    copy_fixture(&root);
    let mut session = session_at(&root);
    let tree = session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::State { tree, .. } => Some(tree),
            _ => None,
        })
        .last()
        .expect("a state was sent");
    let mut found = Vec::new();
    kinds(&tree, &mut found);
    let kind_of = |id: &str| found.iter().find(|(i, _)| i == id).map(|(_, k)| k.as_str());
    assert_eq!(kind_of("stack1"), Some("column"));
    assert_eq!(kind_of("stack2"), Some("row"));
    assert_eq!(kind_of("group1"), Some("group"));
    assert!(found.iter().all(|(_, kind)| kind != "stack"));
}
