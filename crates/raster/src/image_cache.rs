use crate::resources::RenderContext;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tracing::debug;

/// What an SVG linked to while the recorder was on: each href, as written, with the bytes read,
/// and the hrefs that could not be read.
#[derive(Debug, Clone, Default)]
pub struct RecordedLinks {
    pub found: BTreeMap<String, Arc<Vec<u8>>>,
    pub missing: BTreeSet<String>,
}

/// The files SVG images link to, by the SVG's file (feature 014, R-05a).
#[derive(Default)]
pub(crate) struct SvgLinks {
    /// Where a link table is set, links are served from it and never from disk.
    tables: HashMap<String, BTreeMap<String, Arc<Vec<u8>>>>,
    recorded: HashMap<String, RecordedLinks>,
}

impl SvgLinks {
    pub fn set_table(&mut self, file: &Path, links: BTreeMap<String, Vec<u8>>) {
        let table = links.into_iter().map(|(k, v)| (k, Arc::new(v))).collect();
        self.tables.insert(file_key(file), table);
    }

    pub fn recorded(&self, file: &Path) -> RecordedLinks {
        self.recorded
            .get(&file_key(file))
            .cloned()
            .unwrap_or_default()
    }
}

/// How deep SVG files may link other SVG files, which also ends a file that links itself.
const MAX_SVG_DEPTH: u8 = 8;

/// The bytes behind `href` in the SVG `svg`, and the folder links in them are relative to.
fn read_link(
    ctx: &RenderContext,
    svg: &str,
    folder: &Path,
    href: &str,
) -> Option<(Arc<Vec<u8>>, PathBuf)> {
    let from_table = ctx
        .svg_links
        .lock()
        .unwrap()
        .tables
        .get(svg)
        .map(|table| table.get(href).cloned());
    if let Some(entry) = from_table {
        return entry.map(|data| (data, folder.to_path_buf()));
    }
    let file = folder.join(href);
    let data = std::fs::read(&file).ok().map(Arc::new);
    if ctx.recording() {
        let mut links = ctx.svg_links.lock().unwrap();
        let record = links.recorded.entry(svg.to_string()).or_default();
        match &data {
            Some(data) => {
                record.found.insert(href.to_string(), data.clone());
            }
            None => {
                record.missing.insert(href.to_string());
            }
        }
    }
    let folder = file.parent().unwrap_or(Path::new("")).to_path_buf();
    data.map(|data| (data, folder))
}

/// Parsing options for the SVG whose file is `svg`: fonts from the context, and relative links
/// resolved against `folder`, the folder of the file being parsed.
fn svg_options<'a>(
    ctx: &'a RenderContext,
    svg: &'a str,
    folder: PathBuf,
    depth: u8,
) -> usvg::Options<'a> {
    let resolve = move |href: &str, _: &usvg::Options| {
        let (data, folder) = read_link(ctx, svg, &folder, href)?;
        let magic = data.as_slice();
        if magic.starts_with(b"\x89PNG") {
            Some(usvg::ImageKind::PNG(data))
        } else if magic.starts_with(b"\xff\xd8\xff") {
            Some(usvg::ImageKind::JPEG(data))
        } else if magic.starts_with(b"GIF8") {
            Some(usvg::ImageKind::GIF(data))
        } else if magic.starts_with(b"RIFF") && magic.get(8..12) == Some(b"WEBP") {
            Some(usvg::ImageKind::WEBP(data))
        } else if depth < MAX_SVG_DEPTH {
            let options = svg_options(ctx, svg, folder, depth + 1);
            usvg::Tree::from_data(&data, &options)
                .ok()
                .map(usvg::ImageKind::SVG)
        } else {
            None
        }
    };
    usvg::Options {
        fontdb: ctx.fontdb(),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(resolve),
        },
        ..Default::default()
    }
}

/// Reports the faces of all the text in a parsed SVG to the font recorder.
fn record_svg_fonts(ctx: &RenderContext, tree: &usvg::Tree) {
    let mut faces = BTreeSet::new();
    collect_faces(tree.root(), &mut faces);
    let database = tree.fontdb();
    for id in faces {
        let Some(family) = database
            .face(id)
            .and_then(|face| face.families.first())
            .map(|(name, _)| name.clone())
        else {
            continue;
        };
        let generic: Vec<&str> = [
            ("serif", fontdb::Family::Serif),
            ("sans-serif", fontdb::Family::SansSerif),
            ("monospace", fontdb::Family::Monospace),
            ("cursive", fontdb::Family::Cursive),
            ("fantasy", fontdb::Family::Fantasy),
        ]
        .into_iter()
        .filter(|(_, generic)| database.family_name(generic) == family)
        .map(|(name, _)| name)
        .collect();
        database.with_face_data(id, |data, index| {
            ctx.fonts
                .lock()
                .unwrap()
                .record_svg_face(data, index, &family, &generic);
        });
    }
}

fn collect_faces(group: &usvg::Group, faces: &mut BTreeSet<fontdb::ID>) {
    for node in group.children() {
        match node {
            usvg::Node::Group(group) => collect_faces(group, faces),
            usvg::Node::Text(text) => faces.extend(
                text.layouted()
                    .iter()
                    .flat_map(|span| &span.positioned_glyphs)
                    .map(|glyph| glyph.font),
            ),
            usvg::Node::Image(image) => {
                if let usvg::ImageKind::SVG(tree) = image.kind() {
                    collect_faces(tree.root(), faces);
                }
            }
            usvg::Node::Path(_) => {}
        }
        node.subroots(|group| collect_faces(group, faces));
    }
}

/// Backend-independent decoded raster image (premultiplied RGBA8888).
pub struct RawPixmap {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub struct OraLayer {
    pub name: String,
    pub pixmap: RawPixmap,
    pub x: i32,
    pub y: i32,
}

pub enum CachedImageKind {
    Svg {
        tree: Box<usvg::Tree>,
        /// Raw SVG bytes, kept so individual layers can be extracted.
        raw_data: Vec<u8>,
    },
    /// Decoded raster image (PNG or JPEG).  No layer support.
    Raster { pixmap: RawPixmap },
    /// Open Raster (ORA) image.  Layers are stored in bottom-to-top render order.
    Ora { layers: Vec<OraLayer> },
}

pub struct CachedImage {
    pub kind: CachedImageKind,
    pub width: f32,
    pub height: f32,
    /// Layer names in document order (bottom-to-top for SVG/ORA).  Empty for JPEG/PNG.
    pub image_layers: Option<Arc<Vec<String>>>,
    /// For SVG, a small picture of which parts are painted, made when first needed.
    pub alpha_mask: OnceLock<Option<AlphaMask>>,
}

/// The alpha channel of an image, at a reduced size.
pub struct AlphaMask {
    pub alpha: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// The longest side of an SVG's alpha mask.
const MASK_SIZE: f32 = 512.0;

impl CachedImage {
    pub fn new(
        kind: CachedImageKind,
        width: f32,
        height: f32,
        image_layers: Option<Arc<Vec<String>>>,
    ) -> Self {
        CachedImage {
            kind,
            width,
            height,
            image_layers,
            alpha_mask: OnceLock::new(),
        }
    }

    /// Whether the pixel at `(u, v)`, each from 0 to 1, has any alpha.
    pub fn opaque_at(&self, u: f64, v: f64) -> Option<bool> {
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return Some(false);
        }
        let pixel = |w: u32, h: u32| {
            let x = ((u * f64::from(w)) as u32).min(w.saturating_sub(1));
            let y = ((v * f64::from(h)) as u32).min(h.saturating_sub(1));
            (x, y)
        };
        match &self.kind {
            CachedImageKind::Raster { pixmap } => {
                let (x, y) = pixel(pixmap.width, pixmap.height);
                pixmap
                    .data
                    .get(((y * pixmap.width + x) * 4 + 3) as usize)
                    .map(|a| *a > 0)
            }
            CachedImageKind::Ora { layers } => {
                let (x, y) = pixel(self.width.max(1.0) as u32, self.height.max(1.0) as u32);
                Some(layers.iter().any(|layer| {
                    let (lx, ly) = (x as i32 - layer.x, y as i32 - layer.y);
                    let p = &layer.pixmap;
                    lx >= 0
                        && ly >= 0
                        && (lx as u32) < p.width
                        && (ly as u32) < p.height
                        && p.data[((ly as u32 * p.width + lx as u32) * 4 + 3) as usize] > 0
                }))
            }
            CachedImageKind::Svg { tree, .. } => {
                let mask = self.alpha_mask.get_or_init(|| svg_mask(tree)).as_ref()?;
                let (x, y) = pixel(mask.width, mask.height);
                Some(mask.alpha[(y * mask.width + x) as usize] > 0)
            }
        }
    }
}

fn svg_mask(tree: &usvg::Tree) -> Option<AlphaMask> {
    let size = tree.size();
    let scale = (MASK_SIZE / size.width().max(size.height())).min(1.0);
    let width = (size.width() * scale).ceil().max(1.0) as u32;
    let height = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(AlphaMask {
        alpha: pixmap
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect(),
        width,
        height,
    })
}

/// Whether an image has a painted pixel at `(u, v)`, if it can be loaded.
pub fn image_opaque_at(ctx: &RenderContext, path: &str, u: f64, v: f64) -> Option<bool> {
    load_image(ctx, path)?.opaque_at(u, v)
}

/// When a file was last changed, used to retry a broken file only after an edit.
type FileStamp = (Option<std::time::SystemTime>, u64);

#[derive(Default)]
pub struct ImageCache {
    entries: HashMap<String, Arc<CachedImage>>,
    failures: HashMap<String, (FileStamp, String)>,
    loads: u64,
}

/// Look up a cached image by path.
pub fn cache_get(ctx: &RenderContext, path: &str) -> Option<Arc<CachedImage>> {
    let guard = ctx.images.lock().unwrap();
    guard.entries.get(path).map(Arc::clone)
}

/// Store a parsed image and return an `Arc` to it.
pub fn cache_store(ctx: &RenderContext, path: String, image: CachedImage) -> Arc<CachedImage> {
    let image = Arc::new(image);
    let image2 = image.clone();
    let mut guard = ctx.images.lock().unwrap();
    guard.entries.insert(path, image2);
    image
}

/// Clear all cached images. Call this before each render request since image
/// files may have changed on disk between requests.
pub fn clear_image_cache(ctx: &RenderContext) {
    let mut guard = ctx.images.lock().unwrap();
    let count = guard.entries.len();
    guard.entries.clear();
    guard.failures.clear();
    if count > 0 {
        debug!(removed = count, "image cache cleared");
    }
}

/// Moves every decoded image and failure record from one context to another,
/// so a rebuilt context still shows the last good version of each file.
pub fn carry_images(from: &RenderContext, to: &RenderContext) {
    let taken = std::mem::take(&mut *from.images.lock().unwrap());
    let mut target = to.images.lock().unwrap();
    target.entries.extend(taken.entries);
    target.failures.extend(taken.failures);
    target.loads += taken.loads;
}

/// How many times an image has actually been read from disk.
pub fn image_load_count(ctx: &RenderContext) -> u64 {
    ctx.images.lock().unwrap().loads
}

/// The file an image path refers to, which is also its key in the cache.
pub fn image_file(ctx: &RenderContext, path: &str) -> PathBuf {
    ctx.resolve_path(path)
}

fn file_key(full: &Path) -> String {
    full.to_string_lossy().into_owned()
}

/// Reads and decodes a file without changing the cache. Each call is one read.
pub fn decode_file(ctx: &RenderContext, full: &Path) -> Result<CachedImage, String> {
    ctx.images.lock().unwrap().loads += 1;
    let data = std::fs::read(full).map_err(|e| e.to_string())?;
    decode_image(ctx, full, data)
}

/// Makes `image` the cached version of `full`, replacing any older one along
/// with its single-layer views and any failure record. Images already handed
/// out keep their own pixels.
pub fn install(ctx: &RenderContext, full: &Path, image: CachedImage) {
    let key = file_key(full);
    let layer_prefix = format!("{key}\0");
    let mut guard = ctx.images.lock().unwrap();
    guard.entries.retain(|k, _| !k.starts_with(&layer_prefix));
    guard.failures.remove(&key);
    guard.entries.insert(key, Arc::new(image));
}

/// The cached version of `full`, if any.
pub fn cached(ctx: &RenderContext, full: &Path) -> Option<Arc<CachedImage>> {
    cache_get(ctx, &file_key(full))
}

/// Loads any supported image format, or returns why it cannot be shown.
pub fn load_image_checked(ctx: &RenderContext, path: &str) -> Result<Arc<CachedImage>, String> {
    let full = ctx.resolve_path(path);
    let key = file_key(&full);
    if let Some(cached) = cache_get(ctx, &key) {
        return Ok(cached);
    }
    // A file that is missing costs almost nothing to check again, and a broken
    // one is only worth reading again after it has changed.
    let metadata = std::fs::metadata(&full).map_err(|e| e.to_string())?;
    let stamp: FileStamp = (metadata.modified().ok(), metadata.len());
    if let Some((failed_stamp, reason)) = ctx.images.lock().unwrap().failures.get(&key)
        && *failed_stamp == stamp
    {
        return Err(reason.clone());
    }
    match decode_file(ctx, &full) {
        Ok(image) => Ok(cache_store(ctx, key, image)),
        Err(reason) => {
            ctx.images
                .lock()
                .unwrap()
                .failures
                .insert(key, (stamp, reason.clone()));
            Err(reason)
        }
    }
}

fn decode_image(ctx: &RenderContext, full: &Path, data: Vec<u8>) -> Result<CachedImage, String> {
    let ext = full
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    decode_as(ctx, full, &ext, data)
}

/// Decodes `data` in the format of the file extension `format`, as the image at `full`. The
/// player uses it for images that come from a package rather than a file.
pub fn decode_as(
    ctx: &RenderContext,
    full: &Path,
    format: &str,
    data: Vec<u8>,
) -> Result<CachedImage, String> {
    const UNDECODABLE: &str = "the file could not be decoded";
    match format {
        "svg" | "svgz" => decode_svg(ctx, full, data).ok_or(UNDECODABLE.to_string()),
        "png" | "jpg" | "jpeg" => decode_raster(&data).ok_or(UNDECODABLE.to_string()),
        "ora" => decode_ora(data).ok_or(UNDECODABLE.to_string()),
        "kra" => {
            let merged =
                fairyflow_assets::kra::read_merged_image(&data).map_err(|e| e.to_string())?;
            let (width, height) = (merged.width() as f32, merged.height() as f32);
            let pixmap = image_to_raw_pixmap(image::DynamicImage::ImageRgba8(merged))
                .ok_or(UNDECODABLE.to_string())?;
            Ok(CachedImage::new(
                CachedImageKind::Raster { pixmap },
                width,
                height,
                None,
            ))
        }
        other => Err(format!("the format \".{other}\" is not supported")),
    }
}

/// Dispatch: load any supported image format (SVG, PNG, JPEG, ORA, KRA) from disk.
pub fn load_image(ctx: &RenderContext, path: &str) -> Option<Arc<CachedImage>> {
    load_image_checked(ctx, path).ok()
}

/// Parses the SVG of the file `full`.
fn parse_svg(ctx: &RenderContext, full: &Path, data: &[u8]) -> Option<usvg::Tree> {
    let key = file_key(full);
    let folder = full.parent().unwrap_or(Path::new("")).to_path_buf();
    let tree = usvg::Tree::from_data(data, &svg_options(ctx, &key, folder, 0)).ok()?;
    if ctx.recording() {
        record_svg_fonts(ctx, &tree);
    }
    Some(tree)
}

fn decode_svg(ctx: &RenderContext, full: &Path, data: Vec<u8>) -> Option<CachedImage> {
    let tree = parse_svg(ctx, full, &data)?;
    let svg_size = tree.size();
    let image_layers = Arc::new(svg_layer_labels(&data));
    Some(CachedImage::new(
        CachedImageKind::Svg {
            tree: Box::new(tree),
            raw_data: data,
        },
        svg_size.width(),
        svg_size.height(),
        Some(image_layers),
    ))
}

fn decode_raster(data: &[u8]) -> Option<CachedImage> {
    let img = image::load_from_memory(data).ok()?;
    let width = img.width() as f32;
    let height = img.height() as f32;
    let pixmap = image_to_raw_pixmap(img)?;
    Some(CachedImage::new(
        CachedImageKind::Raster { pixmap },
        width,
        height,
        None,
    ))
}

fn decode_ora(data: Vec<u8>) -> Option<CachedImage> {
    use std::io::Read;
    let cursor = std::io::Cursor::new(data);
    let mut archive = zip::ZipArchive::new(cursor).ok()?;

    let stack_xml = {
        let mut file = archive.by_name("stack.xml").ok()?;
        let mut buf = String::new();
        file.read_to_string(&mut buf).ok()?;
        buf
    };
    let root = xmltree::Element::parse(std::io::Cursor::new(stack_xml.as_bytes())).ok()?;
    let width: f32 = root.attributes.get("w")?.parse().ok()?;
    let height: f32 = root.attributes.get("h")?.parse().ok()?;

    let stack_elem = root.children.iter().find_map(|child| {
        if let xmltree::XMLNode::Element(elem) = child {
            if elem.name == "stack" {
                Some(elem)
            } else {
                None
            }
        } else {
            None
        }
    })?;

    // Collect layer metadata in top-to-bottom stack.xml order.
    let mut layers_info: Vec<(String, String, i32, i32)> = Vec::new();
    for child in &stack_elem.children {
        let xmltree::XMLNode::Element(elem) = child else {
            continue;
        };
        if elem.name != "layer" {
            continue;
        }
        let name = elem.attributes.get("name").cloned().unwrap_or_default();
        let src = elem.attributes.get("src").cloned().unwrap_or_default();
        let x: i32 = elem
            .attributes
            .get("x")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let y: i32 = elem
            .attributes
            .get("y")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        layers_info.push((name, src, x, y));
    }

    // Store layer names bottom-to-top (consistent with SVG document order).
    let image_layers: Vec<String> = layers_info.iter().rev().map(|(n, ..)| n.clone()).collect();

    // Decode layer PNGs and store in bottom-to-top render order.
    let mut ora_layers: Vec<OraLayer> = Vec::new();
    for (name, src, x, y) in layers_info.iter().rev() {
        let png_data = {
            let Ok(mut file) = archive.by_name(src) else {
                continue;
            };
            let mut buf = Vec::new();
            if file.read_to_end(&mut buf).is_err() {
                continue;
            }
            buf
        };
        let Ok(img) = image::load_from_memory(&png_data) else {
            continue;
        };
        let Some(pixmap) = image_to_raw_pixmap(img) else {
            continue;
        };
        ora_layers.push(OraLayer {
            name: name.clone(),
            pixmap,
            x: *x,
            y: *y,
        });
    }

    Some(CachedImage::new(
        CachedImageKind::Ora { layers: ora_layers },
        width,
        height,
        Some(Arc::new(image_layers)),
    ))
}

/// Convert a decoded `DynamicImage` to a `RawPixmap` with premultiplied alpha.
pub fn image_to_raw_pixmap(img: image::DynamicImage) -> Option<RawPixmap> {
    let rgba = img.into_rgba8();
    let width = rgba.width();
    let height = rgba.height();
    let data: Vec<u8> = rgba
        .pixels()
        .flat_map(|p| {
            let [r, g, b, a] = p.0;
            let pm = |c: u8| (c as u32 * a as u32 / 255) as u8;
            [pm(r), pm(g), pm(b), a]
        })
        .collect();
    Some(RawPixmap {
        data,
        width,
        height,
    })
}

/// Return the `inkscape:label` values of all direct-child `<g>` layer elements
/// in the SVG, in document order.  Elements without a label are skipped.
pub fn svg_layer_labels(data: &[u8]) -> Vec<String> {
    let Ok(root) = xmltree::Element::parse(std::io::Cursor::new(data)) else {
        return Vec::new();
    };
    root.children
        .iter()
        .filter_map(|child| {
            let xmltree::XMLNode::Element(elem) = child else {
                return None;
            };
            if elem.name != "g" {
                return None;
            }
            inkscape_label(elem).map(str::to_owned)
        })
        .collect()
}

/// Return a modified copy of the SVG bytes where every direct-child `<g>`
/// element that carries an `inkscape:label` attribute whose value does **not**
/// equal `target_label` is hidden by setting `display:none` in its `style`.
pub fn svg_show_only_layer(data: &[u8], target_label: &str) -> Vec<u8> {
    let Ok(mut root) = xmltree::Element::parse(std::io::Cursor::new(data)) else {
        return data.to_vec();
    };

    for child in &mut root.children {
        let xmltree::XMLNode::Element(elem) = child else {
            continue;
        };
        if elem.name != "g" {
            continue;
        }
        let Some(label) = inkscape_label(elem) else {
            continue;
        };
        if label == target_label {
            continue;
        }
        let current = elem.attributes.get("style").cloned().unwrap_or_default();
        elem.attributes
            .insert("style".to_string(), css_display_none(&current));
    }

    let mut output = Vec::new();
    root.write(&mut output).ok();
    output
}

fn inkscape_label(elem: &xmltree::Element) -> Option<&str> {
    elem.attributes.get("label").map(String::as_str)
}

fn css_display_none(style: &str) -> String {
    let mut parts: Vec<&str> = style
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with("display"))
        .collect();
    parts.push("display:none");
    parts.join(";")
}

/// Load (or create from cache) a single-layer view of the SVG at `path`.
pub fn load_svg_layer(
    ctx: &RenderContext,
    path: &str,
    layer_label: &str,
) -> Option<Arc<CachedImage>> {
    // Keyed by the file, so installing a new version removes it.
    let cache_key = format!("{}\0{}", file_key(&ctx.resolve_path(path)), layer_label);
    if let Some(cached) = cache_get(ctx, &cache_key) {
        return Some(cached);
    }

    let base = load_image(ctx, path)?;
    let raw_data = match &base.kind {
        CachedImageKind::Svg { raw_data, .. } => raw_data.clone(),
        _ => return None,
    };

    let modified = svg_show_only_layer(&raw_data, layer_label);

    let tree = parse_svg(ctx, &ctx.resolve_path(path), &modified)?;
    let svg_size = tree.size();
    let cached = CachedImage::new(
        CachedImageKind::Svg {
            tree: Box::new(tree),
            raw_data: modified,
        },
        svg_size.width(),
        svg_size.height(),
        None,
    );
    Some(cache_store(ctx, cache_key, cached))
}

/// Return the natural (intrinsic) pixel size of an image.
pub fn measure_image(ctx: &RenderContext, path: &str) -> Option<(f32, f32)> {
    let cached = load_image(ctx, path)?;
    Some((cached.width, cached.height))
}

/// Return all layer names for the image at `path`, in document order.
pub fn svg_image_layers(ctx: &RenderContext, path: &str) -> Arc<Vec<String>> {
    load_image(ctx, path)
        .map(|c| c.image_layers.clone().unwrap_or_default())
        .unwrap_or_default()
}
