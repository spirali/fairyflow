use ff2_core::Op;
use ff2_project::open_or_create;
use std::collections::HashSet;
use std::fs;

const MANIFEST: &str = r#"# Talk for the conference
schema_version = 1
resolution = [1920, 1080] # full HD
scenes = [
    # the opening
    "intro",
    "middle", # keep short
    "end",
]
font_paths = []
"#;

fn scene(id: &str) -> String {
    format!("{{\n  \"schema_version\": 1,\n  \"id\": \"{id}\",\n  \"elements\": []\n}}\n")
}

#[test]
fn deleting_and_restoring_a_scene_keeps_the_manifest_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("scenes")).unwrap();
    fs::write(dir.path().join("project.toml"), MANIFEST).unwrap();
    for name in ["intro", "middle", "end"] {
        fs::write(dir.path().join(format!("scenes/{name}.json")), scene(name)).unwrap();
    }
    let mut project = open_or_create(dir.path()).ok().unwrap();
    let none = HashSet::new();
    for target in ["intro", "middle", "end"] {
        let id = project
            .document
            .scenes()
            .iter()
            .find(|s| s.name() == target)
            .unwrap()
            .id()
            .clone();
        let inverse = project.document.apply(Op::RemoveScene { id }).unwrap();
        project.files.sync(&project.document, &none).unwrap();
        assert!(!dir.path().join(format!("scenes/{target}.json")).exists());
        project.document.apply(inverse).unwrap();
        project.files.sync(&project.document, &none).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("project.toml")).unwrap(),
            MANIFEST,
            "after restoring {target}"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join(format!("scenes/{target}.json"))).unwrap(),
            scene(target)
        );
    }
}
