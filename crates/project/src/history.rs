//! Per-scene command history: `.history/<scene-id>.jsonl`. A convenience only;
//! nothing is ever run from it.

use crate::atomic::write_atomic;
use fairyflow_core::SceneId;
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const KEEP: usize = 10_000;
const TRIM_ABOVE: usize = 11_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub t: u64,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct History {
    pub entries: Vec<Entry>,
    /// Lines that could not be parsed.
    pub skipped: usize,
}

fn history_path(root: &Path, scene: &SceneId) -> PathBuf {
    root.join(".history").join(format!("{scene}.jsonl"))
}

fn parse_line(line: &str) -> Option<Entry> {
    let value: Value = serde_json::from_str(line).ok()?;
    Some(Entry {
        t: value.get("t")?.as_u64()?,
        text: value.get("text")?.as_str()?.to_string(),
    })
}

fn encode(entry: &Entry) -> String {
    json!({ "t": entry.t, "text": entry.text }).to_string()
}

/// Reads a scene's history, oldest first. Damaged lines are skipped and counted.
pub fn read(root: &Path, scene: &SceneId) -> io::Result<History> {
    let bytes = match fs::read(history_path(root, scene)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(History::default()),
        Err(e) => return Err(e),
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut history = History::default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match parse_line(line) {
            Some(entry) => history.entries.push(entry),
            None => history.skipped += 1,
        }
    }
    let start = history.entries.len().saturating_sub(KEEP);
    history.entries.drain(..start);
    Ok(history)
}

/// Records a command, unless it repeats the previous one.
pub fn append(root: &Path, scene: &SceneId, text: &str, t: u64) -> io::Result<()> {
    let path = history_path(root, scene);
    let existing = match fs::read_to_string(&path) {
        Ok(existing) => existing,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let last = existing.lines().rev().find_map(parse_line);
    if last.is_some_and(|entry| entry.text == text) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let entry = Entry {
        t,
        text: text.to_string(),
    };
    let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
    writeln!(file, "{}", encode(&entry))?;
    drop(file);
    if existing.lines().count() + 1 > TRIM_ABOVE {
        trim(&path, &existing, &entry)?;
    }
    Ok(())
}

fn trim(path: &Path, existing: &str, newest: &Entry) -> io::Result<()> {
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|l| parse_line(l).is_some())
        .map(str::to_string)
        .collect();
    lines.push(encode(newest));
    let start = lines.len().saturating_sub(KEEP);
    let mut text = lines[start..].join("\n");
    text.push('\n');
    write_atomic(path, text.as_bytes())
}

/// Gives scene `to` a copy of scene `from`'s history.
pub fn copy(root: &Path, from: &SceneId, to: &SceneId) -> io::Result<()> {
    let source = history_path(root, from);
    let bytes = match fs::read(&source) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    write_atomic(&history_path(root, to), &bytes)
}
