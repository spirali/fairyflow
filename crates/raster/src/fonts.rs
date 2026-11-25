//! Which fonts text is really set in (feature 014, R-06 and R-07).
//!
//! Fonts are recorded where they are chosen: text layout reports the face of every run, and SVG
//! decoding the face of every glyph. Export embeds exactly those faces, with how generic family
//! names and fallbacks resolved, so a context without system fonts lays text out the same way.

use crate::glyph_cache::{CachedLine, FontKey, FontRun};
use parley::fontique::GenericFamily;
use parley::{FontContext, FontData};
use skrifa::MetadataProvider;
use skrifa::raw::FontRef;
use skrifa::string::StringId;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// One font face that was used.
#[derive(Debug, Clone)]
pub struct RecordedFont {
    pub key: FontKey,
    /// The whole font file.
    pub data: Arc<[u8]>,
    /// The face's index in a collection file; 0 otherwise.
    pub index: u32,
    pub family: String,
}

/// A font file's data, shared with the context that loaded it.
pub type FontBytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// The fallback families of a script: `(script tag, locale, families)`.
pub type ScriptFallback = (String, Option<String>, Vec<String>);

/// The family each generic family name stood for, and the fallbacks used.
pub type RecordedResolution = (BTreeMap<String, String>, Vec<ScriptFallback>);

/// A face found by SVG text, which has no `FontKey` of its own.
struct SvgFace {
    data: Arc<[u8]>,
    index: u32,
    family: String,
}

/// The faces of one context, and what the recorder has seen.
#[derive(Default)]
pub(crate) struct FontStore {
    faces: HashMap<FontKey, FontData>,
    pub recording: bool,
    runs: BTreeSet<FontRun>,
    svg_faces: Vec<SvgFace>,
    svg_generics: BTreeMap<String, String>,
}

/// The family names a face gives itself, the preferred ones first.
fn face_names(data: &[u8], index: u32) -> Vec<String> {
    let Ok(font) = FontRef::from_index(data, index) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for id in [
        StringId::TYPOGRAPHIC_FAMILY_NAME,
        StringId::FAMILY_NAME,
        StringId::WWS_FAMILY_NAME,
    ] {
        let mut all: Vec<_> = font.localized_strings(id).collect();
        all.sort_by_key(|s| s.language().is_none_or(|l| !l.starts_with("en")));
        names.extend(all.iter().map(|s| s.chars().collect::<String>()));
    }
    names
}

fn is_named(names: &[String], wanted: &str) -> bool {
    let wanted = wanted.to_lowercase();
    names.iter().any(|name| name.to_lowercase() == wanted)
}

/// The name the collection knows the face's family by.
fn family_of(font_cx: &mut FontContext, data: &[u8], index: u32) -> String {
    let names = face_names(data, index);
    for name in &names {
        if let Some(id) = font_cx.collection.family_id(name)
            && let Some(canonical) = font_cx.collection.family_name(id)
        {
            return canonical.to_string();
        }
    }
    names.into_iter().next().unwrap_or_default()
}

/// The families a generic family stands for in the collection, in order of preference.
fn generic_candidates(font_cx: &mut FontContext, generic: GenericFamily) -> Vec<String> {
    let ids: Vec<_> = font_cx.collection.generic_families(generic).collect();
    ids.into_iter()
        .filter_map(|id| font_cx.collection.family_name(id).map(str::to_string))
        .collect()
}

fn content_hash(data: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut hasher);
    hasher.finish()
}

impl FontStore {
    pub fn add_face(&mut self, key: FontKey, font: &FontData) {
        self.faces.entry(key).or_insert_with(|| font.clone());
    }

    pub fn data(&self, key: FontKey) -> Option<(FontBytes, u32)> {
        let font = self.faces.get(&key)?;
        Some((Arc::new(font.data.clone()), font.index))
    }

    pub fn record(&mut self, lines: &[Arc<CachedLine>]) {
        if !self.recording {
            return;
        }
        for line in lines {
            for run in &line.runs {
                if !self.runs.contains(run) {
                    self.runs.insert(run.clone());
                }
            }
        }
    }

    /// A face SVG text used. `generic` names the generic families that stand for its family in
    /// the SVG font database.
    pub fn record_svg_face(&mut self, data: &[u8], index: u32, family: &str, generic: &[&str]) {
        for name in generic {
            self.svg_generics
                .insert(name.to_string(), family.to_string());
        }
        let known = self
            .svg_faces
            .iter()
            .any(|f| f.index == index && *f.data == *data);
        if !known {
            self.svg_faces.push(SvgFace {
                data: data.into(),
                index,
                family: family.to_string(),
            });
        }
    }

    pub fn recorded_fonts(&mut self, font_cx: &mut FontContext) -> Vec<RecordedFont> {
        let mut found: BTreeMap<(u64, u32), RecordedFont> = BTreeMap::new();
        let mut add = |key: FontKey, data: &[u8], index: u32, family: String| {
            found
                .entry((content_hash(data), index))
                .or_insert_with(|| RecordedFont {
                    key,
                    data: data.into(),
                    index,
                    family,
                });
        };
        for run in &self.runs {
            if let Some(font) = self.faces.get(&run.font) {
                let data = font.data.as_ref();
                add(
                    run.font,
                    data,
                    font.index,
                    family_of(font_cx, data, font.index),
                );
            }
        }
        // A family whose every character fell back still has to exist where the talk is played:
        // otherwise it would count as missing there and be replaced.
        let unused: BTreeSet<Arc<String>> = self
            .runs
            .iter()
            .map(|run| run.requested.clone())
            .filter(|name| GenericFamily::parse(name).is_none())
            .filter(|name| {
                !self.runs.iter().any(|run| {
                    self.faces.get(&run.font).is_some_and(|font| {
                        is_named(&face_names(font.data.as_ref(), font.index), name)
                    })
                })
            })
            .collect();
        for name in unused {
            let Some(family) = font_cx.collection.family_by_name(&name) else {
                continue;
            };
            let Some(info) = family.default_font() else {
                continue;
            };
            let Some(blob) = info.load(Some(&mut font_cx.source_cache)) else {
                continue;
            };
            let font = FontData::new(blob, info.index());
            let key = FontKey::of(&font);
            add(
                key,
                font.data.as_ref(),
                font.index,
                family.name().to_string(),
            );
            self.faces.entry(key).or_insert(font);
        }
        for face in &self.svg_faces {
            let font = FontData::new(face.data.to_vec().into(), face.index);
            let key = FontKey::of(&font);
            add(key, &face.data, face.index, face.family.clone());
        }
        found.into_values().collect()
    }

    pub fn resolution(&self, font_cx: &mut FontContext) -> RecordedResolution {
        // Each run with the family its face belongs to.
        let used: Vec<(&FontRun, Vec<String>, String)> = self
            .runs
            .iter()
            .filter_map(|run| {
                let font = self.faces.get(&run.font)?;
                let data = font.data.as_ref();
                Some((
                    run,
                    face_names(data, font.index),
                    family_of(font_cx, data, font.index),
                ))
            })
            .collect();
        let mut generics: BTreeMap<String, String> = BTreeMap::new();
        for (run, ..) in &used {
            let Some(generic) = GenericFamily::parse(&run.requested) else {
                continue;
            };
            if generics.contains_key(run.requested.as_str()) {
                continue;
            }
            let candidates = generic_candidates(font_cx, generic);
            let chosen = candidates
                .iter()
                .find(|candidate| {
                    used.iter().any(|(other, names, _)| {
                        other.requested == run.requested && is_named(names, candidate)
                    })
                })
                .or_else(|| candidates.first());
            if let Some(chosen) = chosen {
                generics.insert(run.requested.to_string(), chosen.clone());
            }
        }
        let mut fallbacks: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (run, names, family) in &used {
            let wanted = generics
                .get(run.requested.as_str())
                .map_or(run.requested.as_str(), String::as_str);
            if !is_named(names, wanted) {
                fallbacks
                    .entry(String::from_utf8_lossy(&run.script).into_owned())
                    .or_default()
                    .insert(family.clone());
            }
        }
        // Document text decides; SVG text only adds the generic names it alone used.
        for (generic, family) in &self.svg_generics {
            generics
                .entry(generic.clone())
                .or_insert_with(|| family.clone());
        }
        let fallbacks = fallbacks
            .into_iter()
            .map(|(script, families)| (script, None, families.into_iter().collect()))
            .collect();
        (generics, fallbacks)
    }
}
