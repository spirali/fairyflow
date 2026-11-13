//! Opening a project folder, or creating a new project in one.

use crate::atomic::write_atomic;
use crate::manifest::{self, Manifest, ManifestData};
use crate::migrate::migrate_scene;
use crate::random::new_scene_id;
use crate::scene_files::ProjectFiles;
use ff2_core::format::{SCHEMA_VERSION, scene_from_value, write_scene};
use ff2_core::model::Defaults;
use ff2_core::{Color, Document, Scene, SceneId, Settings};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use thiserror::Error;
use toml_edit::DocumentMut;

pub const MANIFEST_FILE: &str = "project.toml";
pub const SCENES_DIR: &str = "scenes";

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("{0} is not a folder")]
    NotAFolder(PathBuf),
    #[error("{file}: {reason}")]
    Invalid { file: PathBuf, reason: String },
    #[error("{file}: schema version {found} is newer than this editor supports ({SCHEMA_VERSION})")]
    TooNew { file: PathBuf, found: u64 },
    #[error("{file}: {source}")]
    Io { file: PathBuf, source: io::Error },
}

pub struct LoadedProject {
    pub document: Document,
    pub files: ProjectFiles,
    /// Manifest values that could not be used and fell back on their own (feature 015).
    pub problems: Vec<String>,
}

fn invalid(file: &Path, reason: impl ToString) -> ProjectError {
    ProjectError::Invalid {
        file: file.to_path_buf(),
        reason: reason.to_string(),
    }
}

fn io_error(file: &Path, source: io::Error) -> ProjectError {
    ProjectError::Io {
        file: file.to_path_buf(),
        source,
    }
}

pub fn scene_path(root: &Path, name: &str) -> PathBuf {
    root.join(SCENES_DIR).join(format!("{name}.json"))
}

/// Parses the text of a scene file at any supported version. `defaults` are the project's,
/// which older text and code elements are migrated with.
pub fn parse_scene_file(
    path: &Path,
    name: &str,
    text: &str,
    defaults: &Defaults,
) -> Result<Scene, ProjectError> {
    let mut value: serde_json::Value = serde_json::from_str(text).map_err(|e| invalid(path, e))?;
    let found = value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| invalid(path, "schema_version is missing"))?;
    if found > u64::from(SCHEMA_VERSION) {
        return Err(ProjectError::TooNew {
            file: path.to_path_buf(),
            found,
        });
    }
    migrate_scene(&mut value, found as u32, defaults).map_err(|e| invalid(path, e))?;
    scene_from_value(name, value).map_err(|e| invalid(path, e))
}

/// Parses manifest text, checking its version. `previous` are the project colors before this
/// version of the file (empty when opening).
pub fn parse_manifest_file(
    path: &Path,
    text: &str,
    previous: &[(String, Color)],
) -> Result<(DocumentMut, ManifestData), ProjectError> {
    let (document, data) =
        manifest::parse_with_previous(text, previous).map_err(|e| invalid(path, e))?;
    if data.schema_version > SCHEMA_VERSION {
        return Err(ProjectError::TooNew {
            file: path.to_path_buf(),
            found: u64::from(data.schema_version),
        });
    }
    if data.scene_names.is_empty() {
        return Err(invalid(path, "the project has no scenes"));
    }
    let mut seen = HashSet::new();
    for name in &data.scene_names {
        if !seen.insert(name) {
            return Err(invalid(path, format!("scene \"{name}\" is listed twice")));
        }
    }
    Ok((document, data))
}

fn create_project(root: &Path) -> Result<(), ProjectError> {
    create_project_with(root, &Settings::default())
}

/// Creates a new project in `root` with `settings`, such as a theme's defaults. The folder is
/// created if needed. Refuses a folder that already has a project.
pub fn create_project_with(root: &Path, settings: &Settings) -> Result<(), ProjectError> {
    if root.exists() && !root.is_dir() {
        return Err(ProjectError::NotAFolder(root.to_path_buf()));
    }
    let manifest_path = root.join(MANIFEST_FILE);
    if manifest_path.exists() {
        return Err(invalid(
            &manifest_path,
            "a project already exists here".to_string(),
        ));
    }
    let scenes = root.join(SCENES_DIR);
    fs::create_dir_all(&scenes).map_err(|e| io_error(&scenes, e))?;
    let name = "scene-1";
    let scene = Scene::new(new_scene_id(), name.to_string(), Vec::new());
    let path = scene_path(root, name);
    write_atomic(&path, write_scene(&scene).as_bytes()).map_err(|e| io_error(&path, e))?;
    let text = manifest::new_manifest_text(name, settings);
    write_atomic(&manifest_path, text.as_bytes()).map_err(|e| io_error(&manifest_path, e))
}

/// Opens the project in `root`, creating one if the folder has no manifest.
/// Refuses invalid projects without changing anything.
pub fn open_or_create(root: &Path) -> Result<LoadedProject, ProjectError> {
    if root.exists() && !root.is_dir() {
        return Err(ProjectError::NotAFolder(root.to_path_buf()));
    }
    let manifest_path = root.join(MANIFEST_FILE);
    if !manifest_path.exists() {
        create_project(root)?;
    }
    let text = fs::read_to_string(&manifest_path).map_err(|e| io_error(&manifest_path, e))?;
    let (toml, data) = parse_manifest_file(&manifest_path, &text, &[])?;

    let mut last_written: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    last_written.insert(manifest_path.clone(), text.into_bytes());

    let mut scenes = Vec::new();
    let mut id_owner: HashMap<SceneId, String> = HashMap::new();
    for name in &data.scene_names {
        let path = scene_path(root, name);
        let bytes = fs::read(&path).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => invalid(&path, "listed in the manifest but missing"),
            _ => io_error(&path, e),
        })?;
        let text = std::str::from_utf8(&bytes).map_err(|e| invalid(&path, e))?;
        let scene = parse_scene_file(&path, name, text, &data.settings.defaults)?;
        if let Some(other) = id_owner.insert(scene.id().clone(), name.clone()) {
            return Err(invalid(
                &path,
                format!("has the same id as scene \"{other}\""),
            ));
        }
        last_written.insert(path, bytes);
        scenes.push(scene);
    }

    let ids: Vec<SceneId> = scenes.iter().map(|s| s.id().clone()).collect();
    let document =
        Document::new(data.settings.clone(), scenes).map_err(|e| invalid(&manifest_path, e))?;
    let files = ProjectFiles::new(
        root.to_path_buf(),
        Manifest::bind(toml, &data, &ids),
        &document,
        last_written,
    );
    Ok(LoadedProject {
        document,
        files,
        problems: data.problems,
    })
}
