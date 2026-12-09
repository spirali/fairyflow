//! Geometry.

use super::*;

/// A rectangle in logical slide pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Bounds {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Bounds {
        Bounds { x, y, w, h }
    }

    pub(super) fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    pub fn union(self, other: Bounds) -> Bounds {
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        let right = (self.x + self.w).max(other.x + other.w);
        let bottom = (self.y + self.h).max(other.y + other.h);
        Bounds {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        }
    }

    /// The overlap of two boxes, or `None` when they do not overlap.
    pub fn intersect(self, other: Bounds) -> Option<Bounds> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = (self.x + self.w).min(other.x + other.w);
        let bottom = (self.y + self.h).min(other.y + other.h);
        (right >= left && bottom >= top).then(|| Bounds::new(left, top, right - left, bottom - top))
    }

    pub(super) fn expanded(self, margin: f64) -> Bounds {
        Bounds {
            x: self.x - margin,
            y: self.y - margin,
            w: self.w + 2.0 * margin,
            h: self.h + 2.0 * margin,
        }
    }

    pub fn center(self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The point of an anchor. A baseline is resolved by the caller.
    pub fn anchor(self, anchor: Anchor) -> (f64, f64) {
        let (cx, cy) = self.center();
        let (right, bottom) = (self.x + self.w, self.y + self.h);
        match anchor {
            Anchor::Center => (cx, cy),
            Anchor::Left => (self.x, cy),
            Anchor::Right => (right, cy),
            Anchor::Top => (cx, self.y),
            Anchor::Bottom | Anchor::Baseline => (cx, bottom),
            // Only open paths have these, and validation keeps them off boxes.
            Anchor::Start | Anchor::End => (cx, cy),
            Anchor::TopLeft => (self.x, self.y),
            Anchor::TopRight => (right, self.y),
            Anchor::BottomLeft => (self.x, bottom),
            Anchor::BottomRight => (right, bottom),
            Anchor::Fraction(fx, fy) => {
                (self.x + self.w * fx.to_f64(), self.y + self.h * fy.to_f64())
            }
        }
    }
}

/// A 2D affine transform: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Default for Affine {
    fn default() -> Affine {
        Affine::IDENTITY
    }
}

impl From<Affine> for kurbo::Affine {
    fn from(t: Affine) -> kurbo::Affine {
        kurbo::Affine::new([t.a, t.b, t.c, t.d, t.e, t.f])
    }
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub fn translate(x: f64, y: f64) -> Affine {
        Affine {
            e: x,
            f: y,
            ..Affine::IDENTITY
        }
    }

    pub(super) fn scale(x: f64, y: f64) -> Affine {
        Affine {
            a: x,
            d: y,
            ..Affine::IDENTITY
        }
    }

    pub(super) fn rotate_degrees(angle: f64) -> Affine {
        let (sin, cos) = angle.to_radians().sin_cos();
        Affine {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        }
    }

    /// The transform applying `inner` first and then `self`.
    pub fn then_inner(self, inner: Affine) -> Affine {
        Affine {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    pub fn apply(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    pub fn inverse(self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 {
            return None;
        }
        Some(Affine {
            a: self.d / det,
            b: -self.b / det,
            c: -self.c / det,
            d: self.a / det,
            e: (self.c * self.f - self.d * self.e) / det,
            f: (self.b * self.e - self.a * self.f) / det,
        })
    }

    /// The axis-aligned box around a transformed rectangle.
    pub fn apply_bounds(self, bounds: Bounds) -> Bounds {
        let corners = [
            self.apply(bounds.x, bounds.y),
            self.apply(bounds.x + bounds.w, bounds.y),
            self.apply(bounds.x, bounds.y + bounds.h),
            self.apply(bounds.x + bounds.w, bounds.y + bounds.h),
        ];
        let (mut left, mut top) = corners[0];
        let (mut right, mut bottom) = corners[0];
        for (x, y) in corners {
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
        Bounds::new(left, top, right - left, bottom - top)
    }
}
