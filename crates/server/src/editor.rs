//! The markup editor. Typing previews through a copy of the scene, as a gesture
//! does, and the whole session commits as one undo step.

use crate::protocol::{NoticeLevel, ServerMessage};
use crate::session::Session;
use ff2_core::markup::{self, MarkupError};
use ff2_core::timeline::hold_lost_tags;
use ff2_core::{Code, ElementId, ElementKind, Op, Scene, Text};

/// How many UTF-16 code units come before a byte offset, which is how the
/// browser counts positions in text.
fn utf16_offset(source: &str, bytes: usize) -> u32 {
    source[..bytes.min(source.len())].encode_utf16().count() as u32
}

pub(crate) struct EditorSession {
    element: ElementId,
    original: ElementKind,
    /// The latest kind whose source parsed.
    last_valid: ElementKind,
    /// Whether the text in the panel currently fails to parse.
    invalid: bool,
    pub(crate) preview: Option<Scene>,
}

fn source_of(kind: &ElementKind) -> Option<(&str, Option<&str>)> {
    match kind {
        ElementKind::Text(text) => Some((text.markup(), None)),
        ElementKind::Code(code) => Some((code.source(), Some(code.language()))),
        _ => None,
    }
}

fn with_source(kind: &ElementKind, source: &str) -> Result<ElementKind, MarkupError> {
    Ok(match kind {
        ElementKind::Code(code) => {
            markup::parse_code(source)?;
            ElementKind::Code(Code::new(
                source,
                code.language(),
                code.theme().map(str::to_string),
                code.font().map(str::to_string),
                code.size(),
            ))
        }
        _ => {
            markup::parse_text(source)?;
            ElementKind::Text(Text::new(source))
        }
    })
}

/// Text as a Python string literal, for echoed commands.
fn python_string(text: &str) -> String {
    serde_json::to_string(text).expect("strings always serialize")
}

fn commit_echo(id: &ElementId, original: &ElementKind, finished: &ElementKind) -> String {
    let mut lines = Vec::new();
    match (original, finished) {
        (ElementKind::Text(before), ElementKind::Text(after)) => {
            if before.markup() != after.markup() {
                lines.push(format!("{id}.markup = {}", python_string(after.markup())));
            }
        }
        (ElementKind::Code(before), ElementKind::Code(after)) => {
            if before.source() != after.source() {
                lines.push(format!("{id}.source = {}", python_string(after.source())));
            }
            if before.language() != after.language() {
                lines.push(format!(
                    "{id}.language = {}",
                    python_string(after.language())
                ));
            }
        }
        _ => {}
    }
    lines.join("\n")
}

impl Session {
    pub(crate) fn open_editor_at(&mut self, x: f64, y: f64) {
        if self.console_busy() {
            return self.refuse("open_editor_at", crate::console::BUSY);
        }
        let Some(id) = self.resolved().hit_leaf(x, y, &*self.context).cloned() else {
            return;
        };
        if self.is_image(&id) {
            let bounds = self.element_bounds(&id);
            return self.open_in_program(&id, bounds);
        }
        self.open_editor(id);
    }

    fn is_image(&self, id: &ElementId) -> bool {
        self.document
            .scene(&self.current_scene)
            .and_then(|scene| scene.element(id))
            .is_some_and(|e| matches!(e.kind(), ff2_core::model::ElementKind::Image(_)))
    }

    /// Opens an image from the canvas or Properties, echoing the command.
    pub(crate) fn open_in_program(
        &mut self,
        id: &ElementId,
        bounds: Option<crate::protocol::ElementBounds>,
    ) {
        if !self.is_image(id) {
            return;
        }
        self.echo(crate::echo::edit(id));
        let origin = crate::external_editor::Origin::Element {
            id: id.to_string(),
            bounds,
        };
        self.open_file(id, origin);
    }

    fn open_editor(&mut self, id: ElementId) {
        self.commit_editor();
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let Some(element) = scene.element(&id) else {
            return;
        };
        let original = element.kind().clone();
        let Some((source, language)) = source_of(&original) else {
            return;
        };
        let opened = ServerMessage::EditorOpened {
            id: id.to_string(),
            kind: original.name().to_string(),
            source: source.to_string(),
            language: language.unwrap_or("").to_string(),
            languages: if language.is_some() {
                self.context.language_names()
            } else {
                Vec::new()
            },
        };
        self.cancel_gesture();
        self.editor = Some(EditorSession {
            element: id.clone(),
            last_valid: original.clone(),
            original,
            invalid: false,
            preview: None,
        });
        self.selection = vec![id];
        self.send(opened);
        self.publish_state();
        self.request_frame();
    }

    fn preview_editor(&mut self, kind: ElementKind) {
        let scene_id = self.current_scene.clone();
        let Some(session) = &self.editor else {
            return;
        };
        let op = Op::SetElementKind {
            scene: scene_id.clone(),
            id: session.element.clone(),
            kind: kind.clone(),
        };
        let preview = self.document.preview_scene(&scene_id, &[op]);
        match preview {
            Ok(scene) => {
                if let Some(session) = &mut self.editor {
                    session.preview = Some(scene);
                    session.last_valid = kind;
                }
                self.request_frame();
            }
            Err(error) => self.refuse("editor_update", error),
        }
    }

    pub(crate) fn editor_update(&mut self, source: String) {
        let Some(session) = &self.editor else {
            return;
        };
        match with_source(&session.last_valid, &source) {
            Ok(kind) => {
                if let Some(session) = &mut self.editor {
                    session.invalid = false;
                }
                self.send(ServerMessage::EditorError { problem: None });
                self.preview_editor(kind);
            }
            Err(error) => {
                if let Some(session) = &mut self.editor {
                    session.invalid = true;
                }
                self.send(ServerMessage::EditorError {
                    problem: Some(crate::protocol::EditorProblem {
                        from: utf16_offset(&source, error.from),
                        to: utf16_offset(&source, error.to),
                        message: error.message,
                    }),
                });
            }
        }
    }

    pub(crate) fn editor_set_language(&mut self, language: String) {
        let Some(session) = &self.editor else {
            return;
        };
        let ElementKind::Code(code) = &session.last_valid else {
            return;
        };
        let kind = ElementKind::Code(Code::new(
            code.source(),
            language,
            code.theme().map(str::to_string),
            code.font().map(str::to_string),
            code.size(),
        ));
        self.preview_editor(kind);
    }

    /// Applies the session as one undo step, if it changed anything.
    pub(crate) fn commit_editor(&mut self) {
        let Some(session) = self.editor.take() else {
            return;
        };
        self.send(ServerMessage::EditorClosed);
        if session.invalid {
            self.notice(
                NoticeLevel::Warning,
                "The text had an error, so the last valid version was kept.",
                None,
            );
        }
        self.request_frame();
        if session.last_valid == session.original {
            return;
        }
        let text = commit_echo(&session.element, &session.original, &session.last_valid);
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let mut ops = hold_lost_tags(
            scene,
            &self.resolved(),
            &session.element,
            &session.last_valid,
        );
        ops.push(Op::SetElementKind {
            scene: self.current_scene.clone(),
            id: session.element,
            kind: session.last_valid,
        });
        match self.commit(ops) {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("editor_commit", error),
        }
    }

    /// Ends the session and discards it.
    pub(crate) fn cancel_editor(&mut self) {
        if self.editor.take().is_some() {
            self.send(ServerMessage::EditorClosed);
            self.request_frame();
        }
    }
}
