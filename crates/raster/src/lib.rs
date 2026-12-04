pub mod build;
mod color;
pub mod flatten;
mod fonts;
pub mod formula;
pub mod from_resolved;
pub mod glyph_cache;
pub mod highlight;
pub mod image_cache;
pub mod measure;
pub mod path_utils;
pub mod render;
pub mod resources;
mod scene;
pub mod text_decorations;
pub mod text_layout;
pub mod thumbnail;
pub mod transform;

pub use color::Color;
pub use flatten::{ClipFrame, FlatItem, FlatScene, flatten_scene};
pub use scene::{
    Camera, ClipRect, ImageLayer, Inheritable, Node, NodeBox, NodeKind, Paint, PathCommand,
    Position, Scene, Size, Style, TextAlign, TextChild, TextGroup, TextNodeUncommon, TextSpan,
    TextStyle,
};

pub use fonts::{FontBytes, RecordedFont, RecordedResolution, ScriptFallback};
pub use formula::{
    CachedFormula, FormulaDrawing, FormulaPaint, FormulaPath, LateResult, MathError, MathErrorKind,
    TypesetFormula, Typesetter,
};
pub use glyph_cache::{CachedGlyph, CachedLine, FontKey, PathVerb, Variations, prune_text_cache};
pub use image_cache::{RecordedLinks, clear_image_cache, measure_image, svg_image_layers};
pub use path_utils::{
    build_cropped_path_verbs, build_ellipse_verbs, build_path_verbs, build_rounded_rect_verbs,
    offset_verbs, verbs_bounds,
};
pub use resources::RenderContext;
pub use text_decorations::{DecorationKind, DecorationRect, decoration_rects};
pub use text_layout::{LaidOutText, layout_text, measure_text, measure_text_node_pos};
pub use transform::{
    AffineTransform, camera_transform, gradient_line_endpoints, node_z_level, positional_transform,
    transform_node_box,
};

pub use render::{
    ImagePlacement, RasterRenderer, Region, copy_pixels, render_scene, render_scene_fitted,
    span_transform, text_fit_scale,
};

#[cfg(feature = "native")]
pub use render::render_scene_fitted_parallel;

pub use from_resolved::{
    display_scene, frame_size, region_or_frame, render, render_regions, render_regions_into,
};
