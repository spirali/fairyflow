//! Only the files in use are reported, wherever they are (FR-001, R-03).

use fairyflow_project::watcher::ImageWatcher;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(3);
const QUIET: Duration = Duration::from_millis(900);

fn watcher() -> (ImageWatcher, mpsc::Receiver<Vec<PathBuf>>) {
    let (sender, received) = mpsc::channel();
    let watcher = ImageWatcher::new(move |paths| {
        let _ = sender.send(paths);
    })
    .unwrap();
    (watcher, received)
}

fn set(paths: &[&PathBuf]) -> HashSet<PathBuf> {
    paths.iter().map(|p| (*p).clone()).collect()
}

fn settle() {
    std::thread::sleep(Duration::from_millis(150));
}

#[test]
fn a_change_to_a_watched_file_is_reported_with_the_given_path() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("assets/drawing1.kra");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "a").unwrap();
    let (mut watcher, received) = watcher();
    watcher.set_files(&set(&[&file]));
    settle();
    fs::write(&file, "b").unwrap();
    assert_eq!(received.recv_timeout(WAIT).unwrap(), vec![file]);
}

#[test]
fn backups_autosaves_and_other_files_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("drawing1.kra");
    fs::write(&file, "a").unwrap();
    let (mut watcher, received) = watcher();
    watcher.set_files(&set(&[&file]));
    settle();
    fs::write(dir.path().join("drawing1.kra~"), "backup").unwrap();
    fs::write(dir.path().join(".drawing1.kra-autosave.kra"), "autosave").unwrap();
    fs::write(dir.path().join("other.png"), "other").unwrap();
    assert!(received.recv_timeout(QUIET).is_err());
}

#[test]
fn a_file_outside_the_project_is_reported() {
    let project = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("photo.png");
    fs::write(&file, "a").unwrap();
    let relative_style = project.path().join("..").join(
        elsewhere
            .path()
            .strip_prefix(project.path().parent().unwrap())
            .unwrap(),
    );
    let given = relative_style.join("photo.png");
    let (mut watcher, received) = watcher();
    watcher.set_files(&set(&[&given]));
    settle();
    fs::write(&file, "b").unwrap();
    assert_eq!(received.recv_timeout(WAIT).unwrap(), vec![given]);
}

#[test]
fn replacing_a_file_by_renaming_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("drawing1.kra");
    fs::write(&file, "a").unwrap();
    let (mut watcher, received) = watcher();
    watcher.set_files(&set(&[&file]));
    settle();
    let temporary = dir.path().join("drawing1.kra.tmp");
    fs::write(&temporary, "b").unwrap();
    fs::rename(&temporary, &file).unwrap();
    assert_eq!(received.recv_timeout(WAIT).unwrap(), vec![file]);
}

#[test]
fn a_file_removed_from_the_set_is_no_longer_reported() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("a.png");
    let second = tempfile::tempdir().unwrap();
    let other = second.path().join("b.png");
    fs::write(&first, "a").unwrap();
    fs::write(&other, "a").unwrap();
    let (mut watcher, received) = watcher();
    watcher.set_files(&set(&[&first, &other]));
    settle();
    watcher.set_files(&set(&[&first]));
    settle();
    fs::write(&other, "b").unwrap();
    assert!(received.recv_timeout(QUIET).is_err());
    fs::write(&first, "b").unwrap();
    assert_eq!(received.recv_timeout(WAIT).unwrap(), vec![first]);
}

#[test]
fn reading_a_watched_file_is_not_a_change() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.png");
    fs::write(&file, "a").unwrap();
    let (mut watcher, received) = watcher();
    watcher.set_files(&set(&[&file]));
    settle();
    for _ in 0..3 {
        assert_eq!(fs::read(&file).unwrap(), b"a");
    }
    assert!(received.recv_timeout(QUIET).is_err());
}

#[test]
fn one_watcher_reports_project_files_and_images_apart() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    fs::create_dir_all(root.join("scenes")).unwrap();
    let image = root.join("a.png");
    fs::write(&image, "a").unwrap();
    let (project_tx, project) = mpsc::channel();
    let (images_tx, images) = mpsc::channel();
    let mut watcher = ImageWatcher::with_project(
        &root,
        move |paths| {
            let _ = project_tx.send(paths);
        },
        move |paths| {
            let _ = images_tx.send(paths);
        },
    )
    .unwrap();
    watcher.set_files(&set(&[&image]));
    settle();
    fs::write(root.join("scenes/intro.json"), "{}").unwrap();
    assert_eq!(
        project.recv_timeout(WAIT).unwrap(),
        vec![root.join("scenes/intro.json")]
    );
    fs::write(&image, "b").unwrap();
    assert_eq!(images.recv_timeout(WAIT).unwrap(), vec![image.clone()]);
    // An image in the project folder is also a project-folder change, which the project ignores.
    let _ = project.recv_timeout(QUIET);
    fs::write(root.join("scenes/.intro.json.tmp"), "x").unwrap();
    assert!(
        project.recv_timeout(QUIET).is_err(),
        "temporary files are ignored"
    );
    // Watching other images never stops watching the project.
    watcher.set_files(&HashSet::new());
    settle();
    fs::write(root.join("project.toml"), "x").unwrap();
    assert_eq!(
        project.recv_timeout(WAIT).unwrap(),
        vec![root.join("project.toml")]
    );
}
