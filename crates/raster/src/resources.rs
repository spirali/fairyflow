use crate::fonts::{FontBytes, FontStore, RecordedFont, RecordedResolution, ScriptFallback};
use crate::formula::FormulaCache;
use crate::glyph_cache::{FontKey, GlyphCache};
use crate::image_cache::{ImageCache, RecordedLinks, SvgLinks};
use crate::measure::PreparedCache;
use crate::text_layout::TextLayoutEngine;
use fontdb::Database;
use parley::FontContext;
use parley::fontique::{
    Blob, Collection, CollectionOptions, FallbackKey, GenericFamily, Script, SourceCache,
    SourceCacheOptions,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;

/// Everything rendering needs beyond the scene itself: fonts, syntax
/// definitions and caches. It is passed explicitly, so output depends only on
/// the scene and this context. The caches hold derived data and cannot change
/// what is drawn.
pub struct RenderContext {
    font_cx: Mutex<FontContext>,
    fontdb: Mutex<FontDbState>,
    pub syntax_set: SyntaxSet,
    pub theme_set: ThemeSet,
    pub(crate) glyphs: Arc<Mutex<GlyphCache>>,
    pub(crate) images: Mutex<ImageCache>,
    pub(crate) layout: Mutex<TextLayoutEngine>,
    pub(crate) prepared: Mutex<PreparedCache>,
    /// Shared, so that a typesetter's late result can find the cache while it still exists.
    pub(crate) formulas: Arc<Mutex<FormulaCache>>,
    /// The faces text was laid out with, and the font recorder.
    pub(crate) fonts: Arc<Mutex<FontStore>>,
    /// What SVG files link to: recorded, or served from a table.
    pub(crate) svg_links: Mutex<SvgLinks>,
    /// Relative image paths are resolved against this.
    project_root: Mutex<Option<PathBuf>>,
}

/// Tracks the accumulated set of font directories so the database can be
/// rebuilt from scratch whenever new directories are added (fontdb::Database
/// does not implement Clone, so we rebuild rather than patch in place).
struct FontDbState {
    dirs: Vec<PathBuf>,
    system_fonts: bool,
    db: Arc<Database>,
}

impl FontDbState {
    fn build(dirs: &[PathBuf], system_fonts: bool) -> Arc<Database> {
        let mut db = Database::new();
        #[cfg(feature = "native")]
        if system_fonts {
            db.load_system_fonts();
        }
        #[cfg(not(feature = "native"))]
        let _ = system_fonts;
        for dir in dirs {
            db.load_fonts_dir(dir);
        }
        Arc::new(db)
    }
}

impl RenderContext {
    /// Creates a context using `font_dirs`, plus the system's fonts when
    /// `system_fonts` is set and the `native` feature is enabled.
    pub fn new(font_dirs: &[PathBuf], system_fonts: bool) -> RenderContext {
        let system_fonts = system_fonts && cfg!(feature = "native");
        let font_cx = FontContext {
            collection: Collection::new(CollectionOptions {
                shared: true,
                system_fonts,
            }),
            source_cache: SourceCache::new(SourceCacheOptions { shared: true }),
        };
        let glyphs = Arc::new(Mutex::new(GlyphCache::default()));
        let fonts = Arc::new(Mutex::new(FontStore::default()));
        let layout =
            TextLayoutEngine::new(font_cx.clone(), Arc::clone(&glyphs), Arc::clone(&fonts));
        let context = RenderContext {
            font_cx: Mutex::new(font_cx),
            fontdb: Mutex::new(FontDbState {
                dirs: Vec::new(),
                system_fonts,
                db: FontDbState::build(&[], system_fonts),
            }),
            syntax_set: SyntaxSet::load_defaults_newlines(),
            theme_set: ThemeSet::load_defaults(),
            glyphs,
            images: Mutex::new(ImageCache::default()),
            layout: Mutex::new(layout),
            prepared: Mutex::new(PreparedCache::default()),
            formulas: Arc::default(),
            fonts,
            svg_links: Mutex::new(SvgLinks::default()),
            project_root: Mutex::new(None),
        };
        context.load_font_directories(font_dirs);
        context
    }

    pub fn set_project_root(&self, root: PathBuf) {
        *self.project_root.lock().unwrap() = Some(root);
    }

    /// The file an image path refers to.
    pub(crate) fn resolve_path(&self, path: &str) -> PathBuf {
        match &*self.project_root.lock().unwrap() {
            Some(root) => root.join(path),
            None => PathBuf::from(path),
        }
    }

    pub fn font_cx(&self) -> FontContext {
        self.font_cx.lock().unwrap().clone()
    }

    /// Returns a reference-counted handle to the current font database.
    /// Cheap to call — just clones an `Arc`.
    pub fn fontdb(&self) -> Arc<Database> {
        Arc::clone(&self.fontdb.lock().unwrap().db)
    }

    /// Whether `name` resolves to a usable font family: either a CSS generic
    /// (always resolvable via fontique's system defaults/aliases) or a family
    /// actually registered in the collection (system font or loaded via
    /// `load_font_directories`).
    pub fn has_family(&self, name: &str) -> bool {
        if GenericFamily::parse(name).is_some() {
            return true;
        }
        self.font_cx
            .lock()
            .unwrap()
            .collection
            .family_by_name(name)
            .is_some()
    }

    /// Map CSS generic family names to specific fonts via fontique's shared collection.
    /// Only entries present in `aliases` are overridden; unmentioned generic families
    /// continue to use fontique's system defaults.
    ///
    /// Returns the aliases that could not be set, as (generic name, font), so the caller can
    /// tell the author.
    pub fn set_font_aliases<'a>(
        &self,
        aliases: impl IntoIterator<Item = (&'a String, &'a String)>,
    ) -> Vec<(String, String)> {
        let mut font_cx = self.font_cx.lock().unwrap();
        let mut unresolved = Vec::new();
        for (css_name, font_name) in aliases {
            let family =
                GenericFamily::parse(css_name).zip(font_cx.collection.family_by_name(font_name));
            match family {
                Some((generic, family)) => {
                    font_cx
                        .collection
                        .set_generic_families(generic, std::iter::once(family.id()));
                }
                None => unresolved.push((css_name.clone(), font_name.clone())),
            }
        }
        unresolved
    }

    /// A context for a project: fonts from its font folders (relative to `root`), then its
    /// generic-family aliases (feature 015, R-12). Also returns the aliases that could not be set.
    pub fn for_project(
        root: &std::path::Path,
        fonts: &fairyflow_core::FontSettings,
        system_fonts: bool,
    ) -> (RenderContext, Vec<(String, String)>) {
        let dirs: Vec<PathBuf> = fonts.paths.iter().map(|path| root.join(path)).collect();
        let context = RenderContext::new(&dirs, system_fonts);
        context.set_project_root(root.to_path_buf());
        let unresolved = context.set_font_aliases(&fonts.aliases);
        (context, unresolved)
    }

    /// A context with only the fonts given, as `(file data, face index)`, and no system fonts:
    /// how a package's player resolves names (feature 014, R-07). `generic_families` maps each
    /// generic family name to the family it stands for, and `fallbacks` lists the fallback
    /// families of each script.
    pub fn from_embedded(
        fonts: &[(Vec<u8>, u32)],
        generic_families: &BTreeMap<String, String>,
        fallbacks: &[ScriptFallback],
    ) -> RenderContext {
        let context = RenderContext::new(&[], false);
        {
            let mut font_cx = context.font_cx.lock().unwrap();
            let mut database = Database::new();
            // A collection file holds several faces; each file is registered once.
            let mut files: Vec<&[u8]> = Vec::new();
            for (data, _) in fonts {
                if files.contains(&data.as_slice()) {
                    continue;
                }
                files.push(data);
                font_cx
                    .collection
                    .register_fonts(Blob::from(data.clone()), None);
                database.load_font_data(data.clone());
            }
            // SVG text names generic families through the other font database.
            for (generic, family) in generic_families {
                match generic.as_str() {
                    "serif" => database.set_serif_family(family),
                    "sans-serif" => database.set_sans_serif_family(family),
                    "monospace" => database.set_monospace_family(family),
                    "cursive" => database.set_cursive_family(family),
                    "fantasy" => database.set_fantasy_family(family),
                    _ => {}
                }
            }
            context.fontdb.lock().unwrap().db = Arc::new(database);
            for (script, locale, families) in fallbacks {
                let Ok(tag) = <[u8; 4]>::try_from(script.as_bytes()) else {
                    continue;
                };
                let ids: Vec<_> = families
                    .iter()
                    .filter_map(|family| font_cx.collection.family_id(family))
                    .collect();
                let key = match locale {
                    Some(locale) => FallbackKey::from((Script::from_bytes(tag), locale.as_str())),
                    None => FallbackKey::from(Script::from_bytes(tag)),
                };
                font_cx.collection.append_fallbacks(key, ids.into_iter());
            }
        }
        context.set_font_aliases(generic_families);
        context
    }

    /// Turns the font and SVG link recorder on or off. What was recorded is kept.
    pub fn record_fonts(&self, on: bool) {
        self.fonts.lock().unwrap().recording = on;
    }

    pub(crate) fn recording(&self) -> bool {
        self.fonts.lock().unwrap().recording
    }

    /// Every face used while recording, once, in a stable order.
    pub fn recorded_fonts(&self) -> Vec<RecordedFont> {
        let mut font_cx = self.font_cx.lock().unwrap();
        self.fonts.lock().unwrap().recorded_fonts(&mut font_cx)
    }

    /// How names resolved while recording: the family each generic family stood for, and the
    /// fallback families used, by script.
    pub fn recorded_resolution(&self) -> RecordedResolution {
        let mut font_cx = self.font_cx.lock().unwrap();
        self.fonts.lock().unwrap().resolution(&mut font_cx)
    }

    /// The data of a face text was laid out with, and the face's index in it.
    pub fn font_data(&self, key: FontKey) -> Option<(FontBytes, u32)> {
        self.fonts.lock().unwrap().data(key)
    }

    /// Serves the files the SVG at `path` links to from `links` (href, as written in the SVG, to
    /// the file's bytes) instead of the file system. Set before the SVG is decoded.
    pub fn set_svg_links(&self, path: &str, links: BTreeMap<String, Vec<u8>>) {
        let file = self.resolve_path(path);
        self.svg_links.lock().unwrap().set_table(&file, links);
    }

    /// What the SVG at `path` linked to while it was decoded with the recorder on.
    pub fn recorded_svg_links(&self, path: &str) -> RecordedLinks {
        let file = self.resolve_path(path);
        self.svg_links.lock().unwrap().recorded(&file)
    }

    /// Load all font files found (recursively) in the given directories into
    /// both the parley `FontContext` and the usvg `fontdb::Database`.
    pub fn load_font_directories(&self, dirs: &[impl AsRef<std::path::Path>]) {
        const FONT_EXTENSIONS: &[&str] = &["ttf", "otf", "ttc", "otc", "woff", "woff2"];

        let mut font_cx_guard = self.font_cx.lock().unwrap();
        let mut fontdb_guard = self.fontdb.lock().unwrap();

        let mut added_any = false;
        for dir in dirs {
            let dir = dir.as_ref().to_path_buf();
            if fontdb_guard.dirs.contains(&dir) {
                continue;
            }
            fontdb_guard.dirs.push(dir.clone());
            added_any = true;

            for path in walkdir(&dir) {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase());
                if ext.as_deref().is_some_and(|e| FONT_EXTENSIONS.contains(&e)) {
                    match std::fs::read(&path) {
                        Ok(data) => {
                            font_cx_guard
                                .collection
                                .register_fonts(Blob::from(data.clone()), None);
                            tracing::debug!("loaded font {}", path.display());
                        }
                        Err(e) => tracing::warn!("failed to load font {}: {e}", path.display()),
                    }
                }
            }
        }

        if added_any {
            fontdb_guard.db = FontDbState::build(&fontdb_guard.dirs, fontdb_guard.system_fonts);
        }
    }
}

/// Yields all file paths under `root` recursively (best-effort; skips unreadable dirs).
fn walkdir(root: &std::path::Path) -> Vec<PathBuf> {
    let mut result = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) => {
                tracing::warn!("could not read font directory {}: {e}", dir.display());
                continue;
            }
        };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                result.push(path);
            }
        }
    }
    result
}
