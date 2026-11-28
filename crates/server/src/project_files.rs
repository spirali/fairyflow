//! Editing `project.toml` and `prologue.py` inside the editor (feature 012, research R-14).
//!
//! Saving is a file save, not a console command: settings enter the document through the same
//! reload path as an outside edit, so they are one undo step, and the project's code reloads as
//! after any save, if the project is trusted (feature 029, FR-017).

use crate::protocol::{ProjectFile, ServerMessage};
use crate::session::Session;
use std::hash::{Hash, Hasher};

const MANIFEST_FILE: &str = "project.toml";
const PROLOGUE_FILE: &str = "prologue.py";

/// A digest of a file's text, to notice changes made outside the editor. It is only compared
/// with digests from the same server.
pub fn digest(text: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The line a TOML or settings error points at, when it says.
pub fn error_line(message: &str) -> Option<u32> {
    let at = message.find("line ")?;
    let digits: String = message[at + 5..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

impl Session {
    fn project_file_path(&self, file: ProjectFile) -> std::path::PathBuf {
        let name = match file {
            ProjectFile::Settings => MANIFEST_FILE,
            ProjectFile::Prologue => PROLOGUE_FILE,
        };
        self.files.root().join(name)
    }

    fn project_file_text(&self, file: ProjectFile) -> String {
        std::fs::read_to_string(self.project_file_path(file)).unwrap_or_default()
    }

    /// Sends a project file's text to the browser, which opens it in the editor.
    pub(crate) fn open_project_file(&mut self, file: ProjectFile) {
        let text = self.project_file_text(file);
        self.send(ServerMessage::ProjectFile {
            file,
            digest: digest(&text),
            text,
        });
    }

    /// Saves a project file from the editor. Settings are checked first; nothing is written when
    /// they are not valid, or when the file changed on disk since `base_digest`.
    pub(crate) fn save_project_file(
        &mut self,
        file: ProjectFile,
        text: String,
        base_digest: String,
    ) {
        let on_disk = self.project_file_text(file);
        if digest(&on_disk) != base_digest {
            return self.send(ServerMessage::ProjectFileConflict {
                file,
                digest: digest(&on_disk),
            });
        }
        if file == ProjectFile::Settings
            && let Err(message) = fairyflow_project::manifest::parse(&text)
        {
            return self.send(ServerMessage::ProjectFileError {
                file,
                line: error_line(&message),
                message,
            });
        }
        let path = self.project_file_path(file);
        if let Err(error) = fairyflow_project::atomic::write_atomic(&path, text.as_bytes()) {
            return self.send(ServerMessage::ProjectFileError {
                file,
                line: None,
                message: format!("{} could not be written: {error}", path.display()),
            });
        }
        self.send(ServerMessage::ProjectFileSaved {
            file,
            digest: digest(&text),
        });
        match file {
            // The same path as an edit made outside the editor: one undo step.
            ProjectFile::Settings => self.files_changed(&[path]),
            ProjectFile::Prologue => self.prologue_saved(path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_line_is_read_from_the_message() {
        assert_eq!(error_line("TOML parse error at line 3, column 9"), Some(3));
        assert_eq!(error_line("resolution must be positive"), None);
    }

    #[test]
    fn the_digest_changes_with_the_text() {
        assert_eq!(digest("a"), digest("a"));
        assert_ne!(digest("a"), digest("b"));
    }
}
