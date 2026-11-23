#[derive(Debug, Clone, Default)]
pub struct Color(csscolorparser::Color);

impl Color {
    pub fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color(csscolorparser::Color {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        })
    }

    pub fn set_alpha(&mut self, alpha: f32) {
        self.0.a = alpha;
    }

    /// Return the raw RGBA components in [0.0, 1.0] range.
    pub fn to_rgba_f32(&self) -> (f32, f32, f32, f32) {
        let c = &self.0;
        (c.r, c.g, c.b, c.a)
    }

    pub fn is_transparent(&self) -> bool {
        self.0.a == 0.0
    }
}
