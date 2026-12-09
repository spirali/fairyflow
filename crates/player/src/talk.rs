//! A talk loaded from a package: everything it takes to evaluate and draw any moment of it,
//! with no project folder, system fonts or Python (feature 014, R-07, R-14, R-21, R-22).

use crate::PlayerError;
use fairyflow_core::bake::{BakedCalls, BakedScene};
use fairyflow_core::{
    Calls, Document, ElementKind, NoCalls, Place, ResolvedScene, Scene, Settings, Stop,
    evaluate_with, stops,
};
use fairyflow_package::{Package, PackageError};
use fairyflow_raster::{RenderContext, TypesetFormula, display_scene, image_cache};
use std::sync::{Arc, Mutex};
use tiny_skia::Pixmap;

pub struct LoadedTalk {
    document: Document,
    context: RenderContext,
    /// Each scene's place in the talk, in order.
    places: Vec<Place>,
    /// Each scene's baked results, if it calls functions.
    baked: Vec<Option<BakedScene>>,
    stops: Vec<Stop>,
    /// The last moment prepared for drawing. The audience and presenter windows draw the same
    /// moment on each tick, and a talk never changes, so it is evaluated once for both.
    last_display: Mutex<Option<(Stop, Arc<fairyflow_raster::Scene>)>>,
}

fn damaged(reason: impl Into<String>) -> PlayerError {
    PlayerError::Package(PackageError::Damaged(reason.into()))
}

/// A context holding the package's fonts, images and formulas and nothing else.
fn context_of(package: &Package) -> Result<RenderContext, PlayerError> {
    let manifest = &package.manifest;
    let fonts: Vec<(Vec<u8>, u32)> = manifest
        .fonts
        .iter()
        .map(|font| (package.fonts[&font.file].clone(), font.index))
        .collect();
    let fallbacks: Vec<_> = manifest
        .fallbacks
        .iter()
        .map(|f| (f.script.clone(), f.locale.clone(), f.families.clone()))
        .collect();
    let context = RenderContext::from_embedded(&fonts, &manifest.generic_families, &fallbacks);
    for (path, image) in &manifest.images {
        if !image.links.is_empty() || image.format == fairyflow_package::ImageFormat::Svg {
            // An SVG without links gets an empty table: it reads nothing from disk either.
            let links = image
                .links
                .iter()
                .map(|(href, entry)| (href.clone(), package.images[entry].clone()))
                .collect();
            context.set_svg_links(path, links);
        }
        let file = image_cache::image_file(&context, path);
        let decoded = image_cache::decode_as(
            &context,
            &file,
            image.format.extension(),
            package.images[&image.file].clone(),
        )
        .map_err(|_| damaged(format!("{} cannot be decoded", image.file)))?;
        image_cache::install(&context, &file, decoded);
    }
    // The context has no typesetter: formulas are only what the package drew.
    for (source, formula) in &manifest.formulas {
        let svg = String::from_utf8(package.formulas[&formula.file].clone())
            .map_err(|_| damaged(format!("{} is not text", formula.file)))?;
        let typeset = TypesetFormula {
            svg,
            width: formula.width,
            height: formula.height,
            baseline: formula.baseline,
        };
        context
            .pin_formula(source.clone(), typeset)
            .map_err(|_| damaged(format!("{} cannot be drawn", formula.file)))?;
    }
    Ok(context)
}

impl LoadedTalk {
    pub fn from_bytes(bytes: &[u8]) -> Result<LoadedTalk, PlayerError> {
        let package = fairyflow_package::read(bytes)?;
        // An image that is not in the package would be looked for on disk.
        for scene in &package.scenes {
            let mut absent = None;
            scene.walk(&mut |element| {
                if let ElementKind::Image(image) = element.kind()
                    && !package.manifest.images.contains_key(image.path())
                {
                    absent = Some(image.path().to_string());
                }
            });
            if let Some(path) = absent {
                return Err(PackageError::Missing(format!("image \"{path}\"")).into());
            }
        }
        let context = context_of(&package)?;
        let resolution = package.manifest.resolution;
        if resolution.0 == 0 || resolution.1 == 0 {
            return Err(damaged("the slide has no size"));
        }
        let settings = package.manifest.settings.to_settings(resolution);
        let document =
            Document::new(settings, package.scenes).map_err(|error| damaged(error.to_string()))?;
        let places = document
            .scenes()
            .iter()
            .map(|scene| document.place_for(scene))
            .collect();
        let stops = stops(&document);
        Ok(LoadedTalk {
            document,
            context,
            places,
            baked: package.baked,
            stops,
            last_display: Mutex::new(None),
        })
    }

    pub fn scenes(&self) -> &[Scene] {
        self.document.scenes()
    }

    pub fn settings(&self) -> &Settings {
        self.document.settings()
    }

    pub fn context(&self) -> &RenderContext {
        &self.context
    }

    /// The stops of the talk, in order.
    pub fn stops(&self) -> &[Stop] {
        &self.stops
    }

    /// The place of the scene at `scene` in the talk.
    pub fn place(&self, scene: usize) -> Place {
        self.places[scene]
    }

    /// What answers the function calls of a scene: its baked results.
    pub fn calls_for(&self, scene: usize) -> Box<dyn Calls + '_> {
        match &self.baked[scene] {
            Some(baked) => Box::new(BakedCalls { baked }),
            None => Box::new(NoCalls),
        }
    }

    /// The scene at a moment, as the editor resolves it.
    pub fn evaluate(&self, scene: usize, segment: usize, ms: f64) -> ResolvedScene {
        let calls = self.calls_for(scene);
        evaluate_with(
            &self.scenes()[scene],
            self.settings(),
            segment,
            ms,
            &self.context,
            &*calls,
            &self.places[scene],
            false,
        )
    }

    fn display(&self, at: Stop) -> Arc<fairyflow_raster::Scene> {
        let mut last = self.last_display.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((stop, scene)) = &*last
            && *stop == at
        {
            return scene.clone();
        }
        let resolved = self.evaluate(at.scene, at.segment, at.ms);
        let scene = Arc::new(display_scene(&self.context, &resolved, self.settings()));
        *last = Some((at, scene.clone()));
        scene
    }

    /// A moment fitted into `width` x `height` pixels on black, exactly as the editor draws it.
    pub fn still(&self, at: Stop, width: u32, height: u32) -> Pixmap {
        fairyflow_raster::render_scene_fitted(&self.context, &self.display(at), width, height)
    }

    /// A moment of an animation: drawn on every core, with `background` around the slide.
    pub fn frame(
        &self,
        at: Stop,
        width: u32,
        height: u32,
        background: &fairyflow_raster::Color,
    ) -> Pixmap {
        fairyflow_raster::render_scene_fitted_parallel(
            &self.context,
            &self.display(at),
            width,
            height,
            background,
        )
    }
}
