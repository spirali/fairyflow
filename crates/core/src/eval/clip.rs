//! Clip windows: what part of an element its clip fractions leave drawn (feature 032).

use super::*;

impl<M: Measurer> Resolver<'_, M> {
    /// What the clip fractions of `node` are fractions of, in its own coordinates (research
    /// R-03): the box plus the stroke for shapes, the box for text and images, and the union of
    /// the live children for containers.
    fn clip_reference(&mut self, node: usize) -> Bounds {
        let own = self.size(node);
        match self.nodes[node].element.kind() {
            ElementKind::Rect(_) | ElementKind::Ellipse(_) | ElementKind::Path(_) => {
                let margin = self.painted_margin(node);
                own.expanded(margin)
            }
            ElementKind::Group(_) | ElementKind::Component(_) => {
                let inverse = self.world(node).inverse();
                let mut union: Option<Bounds> = None;
                for child in self.nodes[node].children.clone() {
                    if !self.alive[child] {
                        continue;
                    }
                    let reference = self.clip_reference(child);
                    let child_world = self.world(child);
                    let into_own = match inverse {
                        Some(inverse) => inverse.then_inner(child_world),
                        None => continue,
                    };
                    let mapped = into_own.apply_bounds(reference);
                    union = Some(union.map_or(mapped, |u| u.union(mapped)));
                }
                let union = union.unwrap_or(own);
                // A clipped zoom group shows its children only inside its box (research R-08).
                if self.zoom_clips(node) {
                    union
                        .intersect(own)
                        .unwrap_or(Bounds::new(own.x, own.y, 0.0, 0.0))
                } else {
                    union
                }
            }
            _ => own,
        }
    }

    /// Whether `node` is a zoom group that cuts its children at its box (feature 036): never in
    /// a flat evaluation.
    fn zoom_clips(&mut self, node: usize) -> bool {
        let element = self.nodes[node].element;
        !self.flat
            && matches!(
                element.kind(),
                ElementKind::Group(group) if group.zoom_clip() && group.is_zoom_group(element)
            )
    }

    /// The clip window and visible box of `node`, given its animated fractions.
    pub(super) fn clip_of(
        &mut self,
        node: usize,
        fractions: [f64; 4],
    ) -> (Option<ClipWindow>, Option<Bounds>) {
        let boxed = self.zoom_clips(node);
        if fractions.iter().all(|f| *f == 0.0) && !boxed {
            return (None, None);
        }
        let reference = self.clip_reference(node);
        let [left, top, right, bottom] = fractions.map(|f| f.clamp(0.0, 1.0));
        let side = |fraction: f64, at: f64| (fraction != 0.0).then_some(at);
        let mut window = ClipWindow {
            left: side(left, reference.x + left * reference.w),
            top: side(top, reference.y + top * reference.h),
            right: side(right, reference.x + (1.0 - right) * reference.w),
            bottom: side(bottom, reference.y + (1.0 - bottom) * reference.h),
        };
        let reference = if boxed {
            // The trims window intersected with the box: one rectangle in the group's own frame.
            let own = self.size(node);
            let tighter = |side: Option<f64>, edge: f64, keep: fn(f64, f64) -> f64| {
                Some(side.map_or(edge, |at| keep(at, edge)))
            };
            window.left = tighter(window.left, own.x, f64::max);
            window.top = tighter(window.top, own.y, f64::max);
            window.right = tighter(window.right, own.x + own.w, f64::min);
            window.bottom = tighter(window.bottom, own.y + own.h, f64::min);
            own
        } else {
            reference
        };
        let visible = if window.is_empty() {
            Bounds::default()
        } else {
            let x0 = window.left.unwrap_or(reference.x);
            let y0 = window.top.unwrap_or(reference.y);
            let x1 = window.right.unwrap_or(reference.x + reference.w);
            let y1 = window.bottom.unwrap_or(reference.y + reference.h);
            self.world(node).apply_bounds(Bounds::new(
                x0,
                y0,
                (x1 - x0).max(0.0),
                (y1 - y0).max(0.0),
            ))
        };
        (Some(window), Some(visible))
    }

    pub(super) fn painted_margin(&mut self, node: usize) -> f64 {
        let animated = self.paint(node);
        let half = |stroke: Option<ResolvedStroke>| stroke.map_or(0.0, |s| s.width.to_f64() / 2.0);
        // A square end of a dash on a curve reaches past the half width at its corners.
        let outline = |stroke: Option<ResolvedStroke>| {
            let reach = match &stroke {
                Some(s) if s.line_cap == LineCap::Square => std::f64::consts::SQRT_2,
                _ => 1.0,
            };
            half(stroke) * reach
        };
        match self.nodes[node].element.kind() {
            ElementKind::Rect(r) => outline(self.stroke_of(node, &animated, r.stroke())),
            ElementKind::Ellipse(e) => outline(self.stroke_of(node, &animated, e.stroke())),
            // Strokes join with miters (limit 4), so a sharp corner or a chevron head's tip reaches
            // up to four half-widths past the curve; the redrawn area must cover it.
            ElementKind::Path(p) => half(self.stroke_of(node, &animated, p.stroke())) * MITER_LIMIT,
            ElementKind::Text(_) | ElementKind::Code(_) => self
                .text_metrics(node)
                .map_or(0.0, |metrics| metrics.max_font_size / 4.0),
            ElementKind::Math(math) => math.style.size.to_f64() / 4.0,
            _ => 0.0,
        }
    }
}
