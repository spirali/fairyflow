//! The source editor of text, code and math. Typing previews through a copy of the scene, as
//! a gesture does, and the whole session commits as one undo step.

use crate::protocol::{EditorProblem, NoticeLevel, ServerMessage};
use crate::session::Session;
use fairyflow_core::markup::MarkupError;
use fairyflow_core::{Code, ElementId, ElementKind, Op, OpError, Scene, Text};
use fairyflow_raster::RenderContext;

/// How many UTF-16 code units come before a byte offset, which is how the
/// browser counts positions in text.
fn utf16_offset(source: &str, bytes: usize) -> u32 {
    source[..bytes.min(source.len())].encode_utf16().count() as u32
}

pub(crate) struct EditorSession {
    element: ElementId,
    original: ElementKind,
    /// The latest kind whose source parsed, or for math typeset.
    last_valid: ElementKind,
    /// Whether the source in the panel is currently refused.
    invalid: bool,
    pub(crate) preview: Option<Scene>,
    /// A new element that is not in the document until the editor closes (research R-04).
    pub(crate) pending: Option<PendingElement>,
}

/// How a new element from a pending editor is committed.
#[derive(Debug, Clone)]
pub(crate) enum PendingCommit {
    /// Inserted as one transaction and echoed, as the text and code tools do.
    Ops { tool: crate::protocol::Tool },
    /// Run as `{prefix}("…")`, as "+ item" does; failures are shown next to `error_at`.
    Console { prefix: String, error_at: ElementId },
}

#[derive(Debug, Clone)]
pub(crate) struct PendingElement {
    pub placement: fairyflow_core::Placement,
    pub parent: Option<ElementId>,
    pub index: usize,
    pub commit: PendingCommit,
    /// The caret before the first character: x, y and height on the slide.
    pub caret: [f64; 3],
}

/// Whether a text, code or math kind has nothing in it.
fn is_empty(kind: &ElementKind) -> bool {
    kind.source().is_none_or(str::is_empty)
}

/// The source of a text, code or math kind, and the language of code.
fn source_of(kind: &ElementKind) -> Option<(&str, Option<&str>)> {
    let language = match kind {
        ElementKind::Code(code) => Some(code.language()),
        _ => None,
    };
    Some((kind.source()?, language))
}

/// The kind with other source, everything else kept, checked in the element's own mode (rich
/// runs are read only when it is rich; a formula has to typeset). A refusal says what to
/// underline.
fn with_source(
    context: &RenderContext,
    kind: &ElementKind,
    source: &str,
) -> Result<ElementKind, EditorProblem> {
    let next = kind
        .with_source(source)
        .unwrap_or_else(|| ElementKind::Text(Text::new(source, Default::default())));
    let underline = |from, to, message| EditorProblem {
        from: utf16_offset(source, from),
        to: utf16_offset(source, to),
        message,
    };
    let markup = |error: MarkupError| underline(error.from, error.to, error.message);
    match &next {
        ElementKind::Code(code) => {
            code.parsed().map_err(markup)?;
        }
        ElementKind::Text(text) => {
            text.parsed().map_err(markup)?;
        }
        ElementKind::Math(math) => {
            if let Err(error) = &*context.formula(&math.source) {
                let message = OpError::from(error).to_string();
                return Err(underline(error.from, error.to, message));
            }
        }
        _ => unreachable!("with_source gives text, code or math"),
    }
    Ok(next)
}

/// What the author is told when the editor closes on source that is refused.
fn kept_message(kind: &ElementKind) -> &'static str {
    match kind {
        ElementKind::Math(_) => "The formula had an error, so the last valid version was kept.",
        _ => "The text had an error, so the last valid version was kept.",
    }
}

fn commit_echo(id: &ElementId, original: &ElementKind, finished: &ElementKind) -> String {
    let mut lines = Vec::new();
    match (original, finished) {
        (ElementKind::Text(before), ElementKind::Text(after)) => {
            if before.markup() != after.markup() {
                lines.push(format!(
                    "{id}.markup = {}",
                    crate::python::literal(after.markup())
                ));
            }
        }
        (ElementKind::Code(before), ElementKind::Code(after)) => {
            if before.source() != after.source() {
                lines.push(format!(
                    "{id}.source = {}",
                    crate::python::literal(after.source())
                ));
            }
            if before.language() != after.language() {
                lines.push(format!(
                    "{id}.language = {}",
                    crate::python::literal(after.language())
                ));
            }
        }
        (ElementKind::Math(before), ElementKind::Math(after)) if before.source != after.source => {
            let source = crate::python::literal(&after.source);
            lines.push(format!("{id}.source = {source}"));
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
        // In node editing, a double-click on a segment adds a node there.
        if self.shape_editing.node_edit.is_some() && self.insert_node_at(x, y) {
            return;
        }
        let Some(id) = self.hit_at(x, y, true) else {
            return;
        };
        let has_nodes = self
            .document
            .scene(&self.current_scene)
            .and_then(|scene| scene.element(&id))
            .is_some_and(|e| matches!(e.kind(), fairyflow_core::model::ElementKind::Path(_)));
        if has_nodes {
            return self.set_node_edit(Some(id));
        }
        // A double-click reaches into groups, rows and columns: the element under it is selected,
        // whatever it is. Text, code and math select themselves as the editor opens.
        if self.selection != [id] && !self.has_source(&id) {
            self.select(&[id]);
        }
        if self.is_image(&id) {
            let bounds = self.element_bounds(&id);
            return self.open_in_program(&id, bounds);
        }
        self.open_editor(id);
    }

    fn has_source(&self, id: &ElementId) -> bool {
        self.document
            .scene(&self.current_scene)
            .and_then(|scene| scene.element(id))
            .is_some_and(|e| e.kind().source().is_some())
    }

    fn is_image(&self, id: &ElementId) -> bool {
        self.document
            .scene(&self.current_scene)
            .and_then(|scene| scene.element(id))
            .is_some_and(|e| matches!(e.kind(), fairyflow_core::model::ElementKind::Image(_)))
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

    pub(crate) fn open_editor(&mut self, id: ElementId) {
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
            pending: false,
        };
        self.cancel_gesture();
        self.editor = Some(EditorSession {
            element: id,
            last_valid: original.clone(),
            original,
            invalid: false,
            preview: None,
            pending: None,
        });
        self.selection = vec![id];
        self.send(opened);
        self.publish_state();
        self.request_frame();
    }

    /// Opens the editor for a new text, code or math element that is committed when it closes
    /// (research R-04). Nothing is in the document until then.
    pub(crate) fn open_pending_editor(&mut self, kind: ElementKind, pending: PendingElement) {
        self.commit_editor();
        let id = self.peek_element_id(kind.id_prefix());
        let (source, language) = source_of(&kind).unwrap_or(("", None));
        let opened = ServerMessage::EditorOpened {
            id: id.to_string(),
            kind: kind.name().to_string(),
            source: source.to_string(),
            language: language.unwrap_or("").to_string(),
            languages: if language.is_some() {
                self.context.language_names()
            } else {
                Vec::new()
            },
            pending: true,
        };
        self.cancel_gesture();
        self.editor = Some(EditorSession {
            element: id,
            last_valid: kind.clone(),
            original: kind,
            invalid: false,
            preview: None,
            pending: Some(pending),
        });
        self.selection.clear();
        self.send(opened);
        self.publish_state();
        self.request_frame();
    }

    /// The pending element's caret, while nothing is typed yet.
    pub(crate) fn pending_caret(&self) -> Option<[f64; 3]> {
        let session = self.editor.as_ref()?;
        let pending = session.pending.as_ref()?;
        is_empty(&session.last_valid).then_some(pending.caret)
    }

    fn preview_editor(&mut self, kind: ElementKind) {
        let scene_id = self.current_scene.clone();
        let Some(session) = &self.editor else {
            return;
        };
        let op = match &session.pending {
            // An empty new element shows only the caret.
            Some(_) if is_empty(&kind) => {
                if let Some(session) = &mut self.editor {
                    session.preview = None;
                    session.last_valid = kind;
                }
                return self.request_frame();
            }
            Some(pending) => Op::InsertElement {
                scene: scene_id.clone(),
                parent: pending.parent,
                index: pending.index,
                element: fairyflow_core::edit::new_element(
                    self.document.settings(),
                    session.element,
                    pending.placement.clone(),
                    kind.clone(),
                    match pending.commit {
                        PendingCommit::Ops { tool } => self.tool_style(tool),
                        PendingCommit::Console { .. } => None,
                    },
                ),
            },
            None => Op::SetElementKind {
                scene: scene_id.clone(),
                id: session.element,
                kind: kind.clone(),
            },
        };
        let preview = self.document.preview_scene(&scene_id, &[op]);
        match preview {
            Ok(scene) => {
                if let Some(session) = &mut self.editor {
                    self.eval_cache.preview_changed();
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
        match with_source(&self.context, &session.last_valid, &source) {
            Ok(kind) => {
                if let Some(session) = &mut self.editor {
                    session.invalid = false;
                }
                self.send(ServerMessage::EditorError { problem: None });
                self.preview_editor(kind);
            }
            Err(problem) => {
                if let Some(session) = &mut self.editor {
                    session.invalid = true;
                }
                self.send(ServerMessage::EditorError {
                    problem: Some(problem),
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
            code.theme(),
            code.style(),
        ));
        self.preview_editor(kind);
    }

    /// Applies the session as one undo step, if it changed anything.
    pub(crate) fn commit_editor(&mut self) {
        let Some(mut session) = self.editor.take() else {
            return;
        };
        self.send(ServerMessage::EditorClosed);
        if let Some(pending) = session.pending.take() {
            return self.commit_pending(session, pending);
        }
        if session.invalid {
            let message = kept_message(&session.last_valid);
            self.notice(NoticeLevel::Warning, message, None);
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
        let mut ops: Vec<Op> = Vec::new();
        let _ = scene;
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

    /// Commits a new element with everything typed, as one undo step and one echo; an empty
    /// one leaves nothing (FR-002, research R-04).
    fn commit_pending(&mut self, session: EditorSession, pending: PendingElement) {
        self.request_frame();
        if session.invalid {
            let message = kept_message(&session.last_valid);
            self.notice(NoticeLevel::Warning, message, None);
        }
        let kind = session.last_valid;
        if is_empty(&kind) {
            return;
        }
        let Some((source, _)) = source_of(&kind) else {
            return;
        };
        match pending.commit {
            PendingCommit::Console { prefix, error_at } => {
                let text = format!("{prefix}({})", crate::python::literal(source));
                let request = self.server_request();
                self.run_gui_command(
                    text,
                    request,
                    crate::console::GuiAfter {
                        error_at: Some(error_at),
                        ..Default::default()
                    },
                );
            }
            PendingCommit::Ops { tool } => {
                let (x, y) = match &pending.placement {
                    fairyflow_core::Placement::Absolute { x, y } => (*x, *y),
                    _ => (fairyflow_core::Coord::ZERO, fairyflow_core::Coord::ZERO),
                };
                let style = self.tool_style(tool).map(str::to_string);
                let style = style.as_deref();
                let call = crate::echo::source_call(&kind, source, x, y, style);
                let text = match &pending.parent {
                    Some(group) => crate::echo::added_in(group, pending.index, call),
                    None => crate::echo::render(&call),
                };
                let id = session.element;
                let op = Op::InsertElement {
                    scene: self.current_scene.clone(),
                    parent: pending.parent,
                    index: pending.index,
                    element: fairyflow_core::edit::new_element(
                        self.document.settings(),
                        id,
                        pending.placement,
                        kind,
                        style,
                    ),
                };
                match self.commit(vec![op]) {
                    Ok(()) => {
                        self.echo(text);
                        self.remember_element_id(&id);
                        self.tool_finished(&id, tool);
                        self.selection = vec![id];
                        self.publish_state();
                    }
                    Err(error) => self.refuse("editor_commit", error),
                }
            }
        }
    }

    /// Commits the editor's text and adds an arrow ending at the left of one
    /// of its tags, as one undo step (FR-018).
    pub(crate) fn arrow_to_token(&mut self, tag: &str) {
        if self.editor.as_ref().is_some_and(|e| e.pending.is_some()) {
            return self.refuse(
                "arrow_to_token",
                "The new code is not on the slide yet: click outside its editor first.",
            );
        }
        let Some(session) = self.editor.take() else {
            return;
        };
        self.send(ServerMessage::EditorClosed);
        self.request_frame();
        let _scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists")
            .clone();
        let mut ops = Vec::new();
        let mut lines = Vec::new();
        if session.last_valid != session.original {
            lines.push(commit_echo(
                &session.element,
                &session.original,
                &session.last_valid,
            ));
            ops.push(Op::SetElementKind {
                scene: self.current_scene.clone(),
                id: session.element,
                kind: session.last_valid.clone(),
            });
        }
        // Where the tag is once the text is committed.
        let preview = match self.document.preview_scene(&self.current_scene, &ops) {
            Ok(preview) => preview,
            Err(error) => return self.refuse("arrow_to_token", error),
        };
        let resolved = fairyflow_core::evaluate_with(
            &preview,
            self.document.settings(),
            self.timeline.index(),
            self.timeline.ms(),
            &*self.context,
            &self.calls_for(&self.current_scene),
            &self.document.place_for(&preview),
            self.view_mode == crate::protocol::ViewMode::Flat,
        );
        let part = fairyflow_core::Part::Tag(tag.to_string());
        let (Some(element_box), Some(tag_box)) = (
            resolved.bounds_of(&session.element),
            resolved.part_bounds(&session.element, &part),
        ) else {
            return self.refuse(
                "arrow_to_token",
                fairyflow_core::OpError::InvalidBinding(format!(
                    "{} has no tag {tag}",
                    session.element
                )),
            );
        };
        let start = crate::path_ends::EndChoice::Point((
            element_box.x - 200.0,
            tag_box.y + tag_box.h / 2.0,
        ));
        let end_point = (tag_box.x, tag_box.y + tag_box.h / 2.0);
        let end = crate::path_ends::EndChoice::Point(end_point);
        let reference = crate::path_ends::reference_path(&preview, &session.element);
        let id = self.peek_element_id("path");
        let settings = self.document.settings();
        let Some(arrow) = crate::path_ends::new_arrow(settings, None, id, &start, &end) else {
            return;
        };
        // The end follows the tag: it is bound to the tag's left edge.
        let arrow = {
            use fairyflow_core::{PropKey, Value};
            let text = format!("{reference}.tag(\"{tag}\").left_center");
            let fallback = Value::Point(
                fairyflow_core::Coord::from_f64(end_point.0).unwrap_or_default(),
                fairyflow_core::Coord::from_f64(end_point.1).unwrap_or_default(),
            );
            match fairyflow_core::Expr::parse(&text, PropKey::End) {
                Ok(expr) => arrow.with_expr(PropKey::End, expr.with_fallback(fallback)),
                Err(_) => arrow,
            }
        };
        ops.push(Op::InsertElement {
            scene: self.current_scene.clone(),
            parent: None,
            index: preview.elements().len(),
            element: arrow,
        });
        lines.push(format!("{}.arrow_to(\"{tag}\")", session.element));
        match self.commit(ops) {
            Ok(()) => {
                self.echo(lines.join("\n"));
                self.remember_element_id(&id);
                self.selection = vec![id];
                self.publish_state();
            }
            Err(error) => self.refuse("arrow_to_token", error),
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
