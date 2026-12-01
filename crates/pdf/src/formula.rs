//! Formulas as filled paths, the outlines the raster renderer fills (feature 031).

use crate::{paint, shapes, transform, visible};
use fairyflow_raster::{
    AffineTransform, Color, FormulaDrawing, FormulaPaint, NodeBox, transform_node_box,
};
use krilla::paint::FillRule;
use krilla::surface::Surface;

/// Fills `drawing`, `scale` pixels to the em, in the node's box. Parts that take the element's
/// color are painted `color`.
pub(crate) fn draw(
    surface: &mut Surface<'_>,
    (node_box, color, drawing, scale): (&NodeBox, &Color, &FormulaDrawing, f64),
    parent: AffineTransform,
    alpha: f32,
) {
    let to_page = AffineTransform::from_scale(scale as f32, scale as f32)
        .concat(transform_node_box(node_box, parent));
    if !visible(to_page) {
        return;
    }
    surface.push_transform(&transform(to_page));
    for part in &drawing.paths {
        let Some(path) = shapes::build(&part.verbs) else {
            continue;
        };
        let color = match &part.paint {
            FormulaPaint::Inherit => color,
            FormulaPaint::Fixed(color) => color,
        };
        let mut look = shapes::Look::filled(paint(color, alpha));
        if let (tiny_skia::FillRule::EvenOdd, Some(fill)) = (part.fill_rule, look.fill.as_mut()) {
            fill.rule = FillRule::EvenOdd;
        }
        shapes::draw(surface, &path, &look);
    }
    surface.pop();
}
