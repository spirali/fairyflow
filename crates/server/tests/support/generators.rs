//! A generator host written in Rust, whose code the test "edits".

use fairyflow_core::component::{GenerateError, Generators, Inputs, Output, ParamArg, ParamSpec};
use fairyflow_core::{Color, Coord, Element, ElementId, ElementKind, Placement, Rect};
use std::sync::atomic::{AtomicU64, Ordering};

/// `cells`: `n` rectangles, each as high as the "code" says: 40 until `edit`.
#[derive(Default)]
pub struct Cells {
    version: AtomicU64,
    height: AtomicU64,
}

impl Cells {
    /// Stands for a load that registered the generator with new code.
    pub fn edit(&self, height: u64) {
        self.height.store(height, Ordering::SeqCst);
        self.version.fetch_add(1, Ordering::SeqCst);
    }
}

impl Generators for Cells {
    fn has(&self, name: &str) -> bool {
        name == "cells"
    }
    fn signature(&self, _name: &str) -> Option<Vec<ParamSpec>> {
        None
    }
    fn generate(
        &self,
        _name: &str,
        inputs: &Inputs,
        _env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        let count = inputs
            .params
            .iter()
            .find_map(|(name, arg)| match arg {
                ParamArg::Scalar(value) if name == "n" => value.as_number(),
                _ => None,
            })
            .unwrap_or(0.0) as u64;
        let height = match self.height.load(Ordering::SeqCst) {
            0 => 40,
            edited => edited,
        };
        let children = (0..count)
            .map(|i| {
                Element::new(
                    ElementId::new("rect", i + 1),
                    Placement::at(Coord::from_pixels(0), Coord::from_pixels(i as i32 * 100)),
                    ElementKind::Rect(Rect::new(
                        (Coord::from_pixels(10), Coord::from_pixels(height as i32)),
                        Color::from_rgba8(1, 2, 3, 255),
                        None,
                        Coord::ZERO,
                    )),
                )
                .with_name(format!("cell{i}"))
            })
            .collect();
        Ok(Output {
            children,
            ports: Vec::new(),
            values: Vec::new(),
        })
    }
    fn generation(&self, _name: &str) -> u64 {
        1 + self.version.load(Ordering::SeqCst)
    }
    fn changes(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }
}
