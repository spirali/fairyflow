//! The persistent document. Fields are private to this crate, so the op layer
//! is the only way to change a document.

use crate::color::Color;
use crate::coord::Coord;
use crate::ids::{ElementId, SceneId, is_valid_element_name, is_valid_scene_name};
use crate::op::OpError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defaults {
    pub background: Color,
    pub fill: Color,
    pub stroke: Option<Color>,
    pub stroke_width: Coord,
    pub corner_radius: Coord,
}

impl Default for Defaults {
    fn default() -> Defaults {
        Defaults {
            background: Color::from_rgba8(0x14, 0x15, 0x1f, 0xff),
            fill: Color::from_rgba8(0x96, 0x8a, 0xe0, 0xff),
            stroke: None,
            stroke_width: Coord::ZERO,
            corner_radius: Coord::ZERO,
        }
    }
}

/// Project-wide values stored in the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub resolution: (u32, u32),
    pub defaults: Defaults,
    pub font_paths: Vec<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            resolution: (1920, 1080),
            defaults: Defaults::default(),
            font_paths: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stroke {
    pub color: Color,
    pub width: Coord,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub(crate) x: Coord,
    pub(crate) y: Coord,
    pub(crate) w: Coord,
    pub(crate) h: Coord,
    pub(crate) fill: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stroke: Option<Stroke>,
    pub(crate) corner_radius: Coord,
}

impl Rect {
    pub fn new(
        (x, y): (Coord, Coord),
        (w, h): (Coord, Coord),
        fill: Color,
        stroke: Option<Stroke>,
        corner_radius: Coord,
    ) -> Rect {
        Rect {
            x,
            y,
            w,
            h,
            fill,
            stroke,
            corner_radius,
        }
    }

    pub fn x(&self) -> Coord {
        self.x
    }
    pub fn y(&self) -> Coord {
        self.y
    }
    pub fn w(&self) -> Coord {
        self.w
    }
    pub fn h(&self) -> Coord {
        self.h
    }
    pub fn fill(&self) -> Color {
        self.fill
    }
    pub fn stroke(&self) -> Option<Stroke> {
        self.stroke
    }
    pub fn corner_radius(&self) -> Coord {
        self.corner_radius
    }

    pub(crate) fn validate(&self) -> Result<(), OpError> {
        let stroke_ok = self.stroke.is_none_or(|s| s.width > Coord::ZERO);
        if self.w > Coord::ZERO
            && self.h > Coord::ZERO
            && self.corner_radius >= Coord::ZERO
            && stroke_ok
        {
            Ok(())
        } else {
            Err(OpError::InvalidGeometry)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ElementKind {
    Rect(Rect),
}

impl ElementKind {
    pub fn name(&self) -> &'static str {
        match self {
            ElementKind::Rect(_) => "rect",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Element {
    pub(crate) id: ElementId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    #[serde(flatten)]
    pub(crate) kind: ElementKind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) children: Vec<Element>,
}

impl Element {
    pub fn new(id: ElementId, kind: ElementKind) -> Element {
        Element {
            id,
            name: None,
            kind,
            children: Vec::new(),
        }
    }

    pub fn id(&self) -> &ElementId {
        &self.id
    }
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
    pub fn kind(&self) -> &ElementKind {
        &self.kind
    }
    pub fn children(&self) -> &[Element] {
        &self.children
    }

    fn validate(&self) -> Result<(), OpError> {
        if let Some(name) = &self.name
            && !is_valid_element_name(name)
        {
            return Err(OpError::InvalidName(name.clone()));
        }
        if !self.children.is_empty() {
            // Groups arrive with M3; the format can already represent nesting.
            return Err(OpError::InvalidGeometry);
        }
        match &self.kind {
            ElementKind::Rect(rect) => rect.validate(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub(crate) id: SceneId,
    pub(crate) name: String,
    pub(crate) elements: Vec<Element>,
}

impl Scene {
    pub fn new(id: SceneId, name: String, elements: Vec<Element>) -> Scene {
        Scene { id, name, elements }
    }

    pub fn id(&self) -> &SceneId {
        &self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }

    pub fn element(&self, id: &ElementId) -> Option<&Element> {
        self.elements.iter().find(|e| &e.id == id)
    }

    pub(crate) fn index_of(&self, id: &ElementId) -> Result<usize, OpError> {
        self.elements
            .iter()
            .position(|e| &e.id == id)
            .ok_or_else(|| OpError::UnknownElement(id.to_string()))
    }

    /// Whether `name` is an element ID, or the name of an element other than `except`.
    pub(crate) fn name_taken(&self, name: &str, except: Option<&ElementId>) -> bool {
        self.elements.iter().any(|e| {
            e.id.as_str() == name || (Some(&e.id) != except && e.name.as_deref() == Some(name))
        })
    }

    /// Checks everything a scene must satisfy, independent of the project.
    pub fn validate(&self) -> Result<(), OpError> {
        if !is_valid_scene_name(&self.name) {
            return Err(OpError::InvalidName(self.name.clone()));
        }
        let mut seen = HashSet::new();
        for element in &self.elements {
            element.validate()?;
            if !seen.insert(element.id.as_str()) {
                return Err(OpError::NameCollision(element.id.to_string()));
            }
        }
        for element in &self.elements {
            if let Some(name) = element.name.as_deref()
                && !seen.insert(name)
            {
                return Err(OpError::NameCollision(name.to_string()));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub(crate) settings: Settings,
    pub(crate) scenes: Vec<Scene>,
}

impl Document {
    /// Builds a document, checking every rule the op layer maintains.
    pub fn new(settings: Settings, scenes: Vec<Scene>) -> Result<Document, OpError> {
        if scenes.is_empty() {
            return Err(OpError::LastScene);
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for scene in &scenes {
            scene.validate()?;
            if !ids.insert(scene.id.clone()) {
                return Err(OpError::DuplicateScene(scene.id.to_string()));
            }
            if !names.insert(scene.name.clone()) {
                return Err(OpError::NameCollision(scene.name.clone()));
            }
        }
        Ok(Document { settings, scenes })
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }
    pub fn scenes(&self) -> &[Scene] {
        &self.scenes
    }

    pub fn scene(&self, id: &SceneId) -> Option<&Scene> {
        self.scenes.iter().find(|s| &s.id == id)
    }

    fn name_is_free(&self, name: &str) -> bool {
        self.scenes.iter().all(|s| s.name != name)
    }

    /// The first free name of the form `scene-N`.
    pub fn next_scene_name(&self) -> String {
        (1u32..)
            .map(|n| format!("scene-{n}"))
            .find(|name| self.name_is_free(name))
            .expect("some number is free")
    }

    /// A free name for a copy of the scene called `original`.
    pub fn copy_scene_name(&self, original: &str) -> String {
        let base: String = original.chars().take(58).collect();
        let first = format!("{base}-copy");
        if self.name_is_free(&first) {
            return first;
        }
        (2u32..)
            .map(|n| format!("{base}-copy{n}"))
            .find(|name| self.name_is_free(name))
            .expect("some number is free")
    }

    pub(crate) fn scene_index(&self, id: &SceneId) -> Result<usize, OpError> {
        self.scenes
            .iter()
            .position(|s| &s.id == id)
            .ok_or_else(|| OpError::UnknownScene(id.to_string()))
    }
}
