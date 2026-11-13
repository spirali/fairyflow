//! Turns changes made to project files outside the editor into one transaction.

use crate::load::{MANIFEST_FILE, SCENES_DIR, parse_manifest_file, parse_scene_file, scene_path};
use crate::manifest::{Manifest, ManifestData};
use crate::scene_files::ProjectFiles;
use ff2_core::{Document, Op, Scene, SceneId, Transaction};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Reload {
    pub transaction: Transaction,
    /// Files whose content could not be used, with the reason.
    pub invalid: Vec<(PathBuf, String)>,
    /// Project colors removed while in use: the name, how many uses now hold its last value, and
    /// that value (feature 015, R-10).
    pub replaced_colors: Vec<(String, usize, ff2_core::Color)>,
    /// Manifest values that could not be used and fell back on their own.
    pub problems: Vec<String>,
}

/// `Some` with the file's name stem if `path` is a file in the scenes folder.
fn scene_name_of(root: &Path, path: &Path) -> Option<String> {
    let scenes = root.join(SCENES_DIR);
    if path.parent() != Some(scenes.as_path()) || path.extension()? != "json" {
        return None;
    }
    Some(path.file_stem()?.to_string_lossy().into_owned())
}

fn temporary_name(index: usize) -> String {
    format!("reload-temporary-{index}")
}

/// The ops that turn `document` into `target`. Scenes are matched by ID, and
/// names being reused are moved aside first so no intermediate state collides.
fn diff(document: &Document, target: &[Scene], settings: &ManifestData) -> Vec<Op> {
    let mut ops = Vec::new();
    let target_ids: HashSet<&SceneId> = target.iter().map(|s| s.id()).collect();
    let target_by_id: HashMap<&SceneId, &Scene> = target.iter().map(|s| (s.id(), s)).collect();
    let existing: HashSet<&SceneId> = document.scenes().iter().map(|s| s.id()).collect();

    for (index, scene) in document.scenes().iter().enumerate() {
        let leaving_name = target_by_id
            .get(scene.id())
            .is_none_or(|t| t.name() != scene.name());
        if leaving_name {
            ops.push(Op::RenameScene {
                id: scene.id().clone(),
                name: temporary_name(index),
            });
        }
    }

    let mut order: Vec<SceneId> = document.scenes().iter().map(|s| s.id().clone()).collect();
    for scene in target {
        if !existing.contains(scene.id()) {
            ops.push(Op::InsertScene {
                index: order.len(),
                scene: scene.clone(),
            });
            order.push(scene.id().clone());
        }
    }

    for scene in document.scenes() {
        if let Some(wanted) = target_by_id.get(scene.id()) {
            if wanted.name() != scene.name() {
                ops.push(Op::RenameScene {
                    id: scene.id().clone(),
                    name: wanted.name().to_string(),
                });
            }
            if wanted.elements() != scene.elements() {
                ops.push(Op::ReplaceScene {
                    scene: (*wanted).clone(),
                });
            }
        }
    }

    for scene in document.scenes() {
        if !target_ids.contains(scene.id()) {
            ops.push(Op::RemoveScene {
                id: scene.id().clone(),
            });
            order.retain(|id| id != scene.id());
        }
    }

    for (index, scene) in target.iter().enumerate() {
        if order[index] != *scene.id() {
            let from = order
                .iter()
                .position(|id| id == scene.id())
                .expect("every target scene is present by now");
            let id = order.remove(from);
            order.insert(index, id.clone());
            ops.push(Op::MoveScene { id, index });
        }
    }

    if &settings.settings != document.settings() {
        ops.push(Op::SetProjectSettings {
            settings: settings.settings.clone(),
        });
    }
    ops
}

/// The project colors that `settings` no longer defines, with their last values.
fn removed_colors(document: &Document, settings: &ManifestData) -> Vec<(String, ff2_core::Color)> {
    document
        .settings()
        .colors
        .iter()
        .filter(|(name, _)| !settings.settings.colors.iter().any(|(n, _)| n == name))
        .cloned()
        .collect()
}

impl ProjectFiles {
    /// Reads `paths` and works out what changed outside the editor. Files that
    /// match what the editor last wrote are not external changes.
    pub fn read_external(&mut self, document: &Document, paths: &[PathBuf]) -> Reload {
        let mut reload = Reload::default();
        let root = self.root().to_path_buf();
        let manifest_path = root.join(MANIFEST_FILE);

        let mut changed: HashMap<PathBuf, Option<Vec<u8>>> = HashMap::new();
        for path in paths {
            if *path != manifest_path && scene_name_of(&root, path).is_none() {
                continue;
            }
            let bytes = fs::read(path).ok();
            if bytes.is_some() && bytes.as_ref() == self.last_written.get(path) {
                self.blocked.remove(path);
                continue;
            }
            if bytes.is_none() && !self.last_written.contains_key(path) {
                continue;
            }
            changed.insert(path.clone(), bytes);
        }
        if changed.is_empty() {
            return reload;
        }

        let manifest_text = match changed.get(&manifest_path) {
            Some(Some(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
            Some(None) => {
                self.block(&manifest_path, "the manifest was removed", &mut reload);
                self.manifest.text()
            }
            None => self.manifest.text(),
        };
        let previous = &document.settings().colors;
        let parsed = match parse_manifest_file(&manifest_path, &manifest_text, previous) {
            Ok(parsed) => parsed,
            Err(error) => {
                self.block(&manifest_path, error.to_string(), &mut reload);
                match parse_manifest_file(&manifest_path, &self.manifest.text(), previous) {
                    Ok(previous) => previous,
                    Err(_) => return reload,
                }
            }
        };
        let (toml, mut data) = parsed;
        let mut manifest_usable = !self.blocked.contains(&manifest_path);
        if changed.contains_key(&manifest_path) {
            reload.problems = std::mem::take(&mut data.problems);
        }
        // Scene files are migrated with, and checked against, the manifest being loaded.
        let defaults = data.settings.defaults.clone();
        let colors = data.settings.colors.clone();

        let by_name: HashMap<&str, &Scene> =
            document.scenes().iter().map(|s| (s.name(), s)).collect();
        let mut target = Vec::new();
        let mut accepted: Vec<(PathBuf, Vec<u8>)> = Vec::new();
        for name in &data.scene_names {
            let path = scene_path(&root, name);
            let current = by_name.get(name.as_str()).copied();
            let bytes = match changed.get(&path) {
                Some(bytes) => bytes.clone(),
                None if current.is_some() => {
                    target.push(current.expect("checked").clone());
                    continue;
                }
                None => fs::read(&path).ok(),
            };
            let scene = match bytes {
                Some(bytes) => {
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    match parse_scene_file(&path, name, &text, &defaults).and_then(|scene| {
                        match scene.unknown_color(&colors) {
                            Some(color) => Err(crate::load::ProjectError::Invalid {
                                file: path.clone(),
                                reason: format!(
                                    "the color \"{color}\" is not a project color; define it under [colors] or replace it"
                                ),
                            }),
                            None => Ok(scene),
                        }
                    }) {
                        Ok(scene) => {
                            self.blocked.remove(&path);
                            accepted.push((path, bytes));
                            Some(scene)
                        }
                        Err(error) => {
                            self.block(&path, error.to_string(), &mut reload);
                            None
                        }
                    }
                }
                None => {
                    self.block(&path, "listed in the manifest but missing", &mut reload);
                    None
                }
            };
            match scene.or_else(|| current.cloned()) {
                Some(scene) => target.push(scene),
                None => manifest_usable = false,
            }
        }

        let unique: HashSet<&SceneId> = target.iter().map(|s| s.id()).collect();
        if unique.len() != target.len() {
            manifest_usable = false;
        }
        if !manifest_usable {
            // Keep the scene list as it was and apply only content changes.
            if !self.blocked.contains(&manifest_path) {
                self.block(
                    &manifest_path,
                    "it lists scenes that cannot be used",
                    &mut reload,
                );
            }
            data.settings = document.settings().clone();
            target = document
                .scenes()
                .iter()
                .map(|scene| {
                    accepted
                        .iter()
                        .find(|(path, _)| *path == scene_path(&root, scene.name()))
                        .and_then(|(path, bytes)| {
                            let text = String::from_utf8_lossy(bytes);
                            parse_scene_file(path, scene.name(), &text, &defaults).ok()
                        })
                        .filter(|new| new.id() == scene.id())
                        .unwrap_or_else(|| scene.clone())
                })
                .collect();
        }

        let mut ops = diff(document, &target, &data);
        // Uses of removed colors get their last values before the new palette applies.
        let removed = removed_colors(document, &data);
        if !removed.is_empty() {
            let (replacing, counts) = ff2_core::palette::replace_removed_colors(&target, &removed);
            let at = ops
                .iter()
                .position(|op| matches!(op, Op::SetProjectSettings { .. }))
                .unwrap_or(ops.len());
            ops.splice(at..at, replacing);
            reload.replaced_colors = removed
                .into_iter()
                .zip(counts)
                .filter(|(_, count)| *count > 0)
                .map(|((name, color), count)| (name, count, color))
                .collect();
        }
        reload.transaction = Transaction::new(ops);
        for (path, bytes) in accepted {
            self.last_written.insert(path, bytes);
        }
        self.on_disk = target
            .iter()
            .map(|s| (s.id().clone(), s.name().to_string()))
            .collect();
        if manifest_usable {
            self.blocked.remove(&manifest_path);
            let ids: Vec<SceneId> = target.iter().map(|s| s.id().clone()).collect();
            self.manifest = Manifest::bind(toml, &data, &ids);
            self.last_written
                .insert(manifest_path, manifest_text.into_bytes());
        }
        reload
    }

    fn block(&mut self, path: &Path, reason: impl ToString, reload: &mut Reload) {
        self.blocked.insert(path.to_path_buf());
        reload
            .invalid
            .push((path.to_path_buf(), reason.to_string()));
    }
}
