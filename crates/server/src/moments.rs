//! Renders moments of a saved project without a window, for the documentation.
//!
//! Uses the editor's own evaluator and renderer, so a picture in the docs looks
//! exactly like the slide in the editor. It only reads the project.

use fairyflow_core::SceneId;
use fairyflow_raster::{RenderContext, render};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum RenderMomentsError {
    #[error("no project in {0}")]
    NoProject(PathBuf),
    #[error("{0}")]
    Project(String),
    #[error("no scene {0}")]
    UnknownScene(String),
    #[error("the scene has segments 1 to {count}, not {asked}")]
    UnknownSegment { asked: usize, count: usize },
    #[error("{0}")]
    BadValue(String),
}

/// One PNG per moment. A moment is a 0-based segment index and a time in
/// milliseconds from the segment's start, or `None` for the segment's end.
/// `scene` is a scene ID or name.
pub fn render_moments(
    root: &Path,
    scene: &str,
    moments: &[(usize, Option<f64>)],
    width: u32,
    system_fonts: bool,
) -> Result<Vec<Vec<u8>>, RenderMomentsError> {
    if !root.join("project.toml").is_file() {
        return Err(RenderMomentsError::NoProject(root.to_path_buf()));
    }
    if !(16..=7680).contains(&width) {
        return Err(RenderMomentsError::BadValue(format!(
            "width must be 16 to 7680 pixels, not {width}"
        )));
    }
    let project = fairyflow_project::load::open_or_create(root)
        .map_err(|error| RenderMomentsError::Project(error.to_string()))?;
    let document = &project.document;
    let found = SceneId::parse(scene)
        .ok()
        .and_then(|id| document.scene(&id))
        .or_else(|| document.scenes().iter().find(|s| s.name() == scene))
        .ok_or_else(|| RenderMomentsError::UnknownScene(scene.to_string()))?;

    let (context, _) = RenderContext::for_project(root, &document.settings().fonts, system_fonts);
    context.set_typesetter(Some(fairyflow_math::shared()));

    let durations = found.durations();
    let settings = document.settings();
    let mut pictures = Vec::with_capacity(moments.len());
    for &(segment, ms) in moments {
        let Some(&duration) = durations.get(segment) else {
            return Err(RenderMomentsError::UnknownSegment {
                asked: segment + 1,
                count: durations.len(),
            });
        };
        let t = match ms {
            None => f64::from(duration),
            Some(ms) if ms.is_finite() && ms >= 0.0 => ms,
            Some(ms) => {
                return Err(RenderMomentsError::BadValue(format!("bad time {ms} ms")));
            }
        };
        let resolved = fairyflow_core::evaluate_with(
            found,
            settings,
            segment,
            t,
            &context,
            &fairyflow_core::NoCalls,
            &document.place_for(found),
            false,
        );
        let pixmap = render(&context, &resolved, settings, width, None);
        let png = pixmap
            .encode_png()
            .map_err(|error| RenderMomentsError::BadValue(error.to_string()))?;
        pictures.push(png);
    }
    Ok(pictures)
}
