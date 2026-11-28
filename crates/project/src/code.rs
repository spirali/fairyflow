//! Which files of a project folder are its Python code (feature 029, research R-01).
//!
//! Watching, trust and module reloading all use this one rule, so a file can never be reloaded
//! without being covered by trust, or the other way round.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// One project code file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CodeFile {
    /// Relative to the project folder, `/`-separated.
    pub path: String,
    /// The file under the project folder's resolved path, as Python is given it.
    pub absolute: PathBuf,
}

/// Whether a folder inside the project can hold project code, judging by its name and contents.
fn is_code_folder(folder: &Path, name: &str) -> bool {
    !name.starts_with('.')
        && name != "__pycache__"
        && name != "node_modules"
        && !folder.join("pyvenv.cfg").exists()
}

fn is_code_name(name: &str) -> bool {
    name.ends_with(".py") && !name.starts_with('.')
}

/// Whether the file at `path` counts, given that its name and folders do. A file that is not
/// there counts too: its removal is a change to the project's code.
fn is_code_target(root: &Path, path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.file_type().is_symlink() => path
            .canonicalize()
            .is_ok_and(|target| target.starts_with(root) && target.is_file()),
        Ok(found) => found.is_file(),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Every folder of the walk, the root first, stopping after `cap` of them. Calls `entry` for each
/// other thing found. Folders are visited level by level in name order, so a capped walk keeps
/// the folders nearest the root and gives the same ones each time.
fn walk(root: &Path, cap: usize, mut entry: impl FnMut(&Path, &str)) -> (Vec<PathBuf>, bool) {
    let mut folders = vec![root.to_path_buf()];
    let mut next = 0;
    let mut capped = false;
    while next < folders.len() {
        let Ok(found) = std::fs::read_dir(&folders[next]) else {
            next += 1;
            continue;
        };
        next += 1;
        let mut found: Vec<_> = found.flatten().collect();
        found.sort_by_key(std::fs::DirEntry::file_name);
        for item in found {
            // A name that is not text cannot be imported.
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            let path = item.path();
            // The type of the entry itself: a symbolic link to a folder is not walked.
            if item.file_type().is_ok_and(|kind| kind.is_dir()) {
                if is_code_folder(&path, &name) {
                    if folders.len() < cap {
                        folders.push(path);
                    } else {
                        capped = true;
                    }
                }
            } else {
                entry(&path, &name);
            }
        }
    }
    (folders, capped)
}

/// The project's code as one walk finds it.
#[derive(Debug, Default)]
pub struct CodeScan {
    /// The folders that can hold project code, the root included, under the root's resolved
    /// path.
    pub folders: BTreeSet<PathBuf>,
    /// The code files in those folders, sorted by their relative paths.
    pub files: Vec<CodeFile>,
    /// There are more folders than the walk was allowed; the rest were left out.
    pub capped: bool,
}

/// Walks the project's code, visiting at most `cap` folders.
pub fn scan(root: &Path, cap: usize) -> CodeScan {
    let Ok(root) = root.canonicalize() else {
        return CodeScan::default();
    };
    let mut files = Vec::new();
    let (folders, capped) = walk(&root, cap, |path, name| {
        if is_code_name(name)
            && is_code_target(&root, path)
            && let Some(relative) = relative_text(&root, path)
        {
            files.push(CodeFile {
                path: relative,
                absolute: path.to_path_buf(),
            });
        }
    });
    files.sort();
    CodeScan {
        folders: folders.into_iter().collect(),
        files,
        capped,
    }
}

/// The project's code files, sorted by their relative paths.
pub fn project_code_files(root: &Path) -> Vec<CodeFile> {
    scan(root, usize::MAX).files
}

/// The folders that can hold project code, the root included, under the root's resolved path.
/// The second value is true when there are more than `cap` and the rest were left out.
pub fn code_folders(root: &Path, cap: usize) -> (BTreeSet<PathBuf>, bool) {
    let found = scan(root, cap);
    (found.folders, found.capped)
}

fn relative_text(root: &Path, path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = path
        .strip_prefix(root)
        .ok()?
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    parts.map(|parts| parts.join("/"))
}

/// The project-relative path of `path` when it is project code. `path` is absolute, under the
/// root as given or as resolved, or relative to the root. A file that no longer exists counts if
/// it would have.
pub fn code_path(root: &Path, path: &Path) -> Option<String> {
    let real = root.canonicalize().ok()?;
    let relative = if path.is_absolute() {
        path.strip_prefix(&real)
            .or_else(|_| path.strip_prefix(root))
            .ok()?
    } else {
        path
    };
    let mut at = real.clone();
    let mut parts = relative.components().peekable();
    while let Some(part) = parts.next() {
        // `..` and the like could lead anywhere.
        let Component::Normal(name) = part else {
            return None;
        };
        let name = name.to_str()?;
        at.push(name);
        if parts.peek().is_none() {
            return (is_code_name(name) && is_code_target(&real, &at))
                .then(|| relative_text(&real, &at))
                .flatten();
        }
        let linked = std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink());
        if linked || !is_code_folder(&at, name) {
            return None;
        }
    }
    None
}

/// Whether `path` is one of the project's code files (see `code_path`).
pub fn is_project_code(root: &Path, path: &Path) -> bool {
    code_path(root, path).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn write(root: &Path, path: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, "x = 1\n").unwrap();
    }

    fn listed(root: &Path) -> Vec<String> {
        project_code_files(root)
            .into_iter()
            .map(|f| f.path)
            .collect()
    }

    #[test]
    fn python_files_in_every_ordinary_folder_are_code() {
        let dir = tempfile::tempdir().unwrap();
        for path in [
            "prologue.py",
            "components/stack.py",
            "components/deep/er.py",
            "scenes/odd.py",
        ] {
            write(dir.path(), path);
        }
        write(dir.path(), "notes.txt");
        write(dir.path(), ".hidden.py");
        assert_eq!(
            listed(dir.path()),
            [
                "components/deep/er.py",
                "components/stack.py",
                "prologue.py",
                "scenes/odd.py"
            ]
        );
        for path in listed(dir.path()) {
            assert!(is_project_code(dir.path(), &dir.path().join(&path)));
            assert!(is_project_code(dir.path(), Path::new(&path)));
        }
        assert!(!is_project_code(dir.path(), &dir.path().join("notes.txt")));
        assert!(!is_project_code(dir.path(), &dir.path().join(".hidden.py")));
    }

    #[test]
    fn generated_and_hidden_folders_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        for path in [
            ".git/hook.py",
            "__pycache__/a.py",
            "node_modules/b.py",
            ".venv/lib/c.py",
            "env/lib/d.py",
        ] {
            write(dir.path(), path);
        }
        std::fs::write(dir.path().join(".venv/pyvenv.cfg"), "").unwrap();
        std::fs::write(dir.path().join("env/pyvenv.cfg"), "").unwrap();
        assert!(listed(dir.path()).is_empty());
        for path in ["env/lib/d.py", ".git/hook.py", "node_modules/b.py"] {
            assert!(!is_project_code(dir.path(), &dir.path().join(path)));
        }
        let (folders, capped) = code_folders(dir.path(), 500);
        assert_eq!(folders.len(), 1);
        assert!(!capped);
    }

    #[test]
    fn links_are_followed_only_to_files_inside_the_project() {
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "far.py");
        write(outside.path(), "folder/inner.py");
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "real.py");
        symlink(outside.path().join("far.py"), dir.path().join("far.py")).unwrap();
        symlink(dir.path().join("real.py"), dir.path().join("near.py")).unwrap();
        symlink(outside.path().join("folder"), dir.path().join("linked")).unwrap();
        assert_eq!(listed(dir.path()), ["near.py", "real.py"]);
        assert!(!is_project_code(dir.path(), &dir.path().join("far.py")));
        assert!(!is_project_code(
            dir.path(),
            &dir.path().join("linked/inner.py")
        ));
        assert!(!is_project_code(dir.path(), &outside.path().join("far.py")));
    }

    #[test]
    fn a_removed_file_is_still_a_code_path_and_escapes_are_not() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            code_path(dir.path(), &dir.path().join("gone/away.py")).as_deref(),
            Some("gone/away.py")
        );
        assert!(!is_project_code(dir.path(), Path::new("../other.py")));
        assert!(!is_project_code(dir.path(), Path::new("a/../../other.py")));
        assert!(!is_project_code(dir.path(), dir.path()));
    }

    #[test]
    fn the_folder_walk_stops_at_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a/x", "b", "c"] {
            std::fs::create_dir_all(dir.path().join(name)).unwrap();
        }
        let (folders, capped) = code_folders(dir.path(), 3);
        let real = dir.path().canonicalize().unwrap();
        assert!(capped);
        assert_eq!(
            folders,
            BTreeSet::from([real.clone(), real.join("a"), real.join("b")])
        );
        assert_eq!(code_folders(dir.path(), 5).0.len(), 5);
    }
}
