//! The stored output of an animated component (research R-06, R-07).
//!
//! An animated component's generator ran once for each distinct input on the 30 fps grid of
//! every segment (plus step-key times). Its outputs are stored as *runs*: a **held** run is one
//! output until the next run starts, and a **blended** run is a template output plus, for each
//! grid frame it covers, the values of the few numbers (*slots*) that vary. Between grid frames
//! the slots blend linearly. A frame whose output is not the template with other numbers (other
//! children, other text, a palette color) starts a new run.
//!
//! One visitor defines both what a slot is and what "the same structure" means, so they cannot
//! disagree. It destructures every element kind without `..`: a new field fails to compile here
//! until it is classed as a slot or as structure. Slot values are the fields' own integers
//! (hundredths of a pixel, ten-thousandths, color channels), so a stored frame is exact and
//! a file diff shows plain numbers.

use super::Output;
use crate::bake::TimePoint;
use crate::color::{Color, ColorRef};
use crate::coord::{Coord, Ratio};
use crate::model::{
    Code, Element, ElementKind, Ellipse, Group, Image, Math, Path, Placement, PortAt, Rect, Text,
    Transform,
};
use crate::style::{DashRef, NumberRef, StyleProps};
use crate::timeline::FRAMES_PER_SECOND;
use serde::{Deserialize, Serialize};

/// The runs of one segment, ordered by start; the first starts at 0.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BakeSegment {
    pub runs: Vec<OutputRun>,
}

/// The generated output over time, one entry per scene segment. Present exactly when the
/// component is animated.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ComponentBake {
    pub segments: Vec<BakeSegment>,
}

/// One output from `start` until the next run, or a template whose slots change per frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputRun {
    pub start: TimePoint,
    #[serde(flatten)]
    pub body: RunBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "run", rename_all = "snake_case")]
pub enum RunBody {
    Held { output: Output },
    Blended(BlendedRun),
}

/// A template and, for each grid point from the run's start, the values of the slots that vary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlendedRun {
    pub template: Output,
    /// Indices into the template's slot order.
    pub slots: Vec<u32>,
    /// `frames[k][i]` is slot `slots[i]` at the run's k-th point.
    pub frames: Vec<Vec<i64>>,
}

// ----- The slot visitor -----

/// Calls `f` with every slot's value, in a fixed order, and stores what it returns.
type Visit<'a> = dyn FnMut(i64) -> i64 + 'a;

fn coord(value: &mut Coord, f: &mut Visit<'_>) {
    let next = f(i64::from(value.hundredths()));
    *value = Coord::from_hundredths(next.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
}

fn ratio(value: &mut Ratio, f: &mut Visit<'_>) {
    let next = f(i64::from(value.ten_thousandths()));
    *value =
        Ratio::from_ten_thousandths(next.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
}

fn pair(value: &mut (Coord, Coord), f: &mut Visit<'_>) {
    coord(&mut value.0, f);
    coord(&mut value.1, f);
}

fn ratios(value: &mut (Ratio, Ratio), f: &mut Visit<'_>) {
    ratio(&mut value.0, f);
    ratio(&mut value.1, f);
}

/// The values set on an element that can change over time, in the order of the properties. The
/// element's appearance follows them.
fn own_slots(own: &mut StyleProps, f: &mut Visit<'_>) {
    let StyleProps {
        fill,
        stroke_color,
        stroke_width,
        dash,
        dash_offset,
        line_cap: _,
        corner_radius,
        start_head: _,
        start_head_size,
        end_head: _,
        end_head_size,
        font: _,
        size,
        weight: _,
        italic: _,
        color: text_color,
        theme: _,
    } = own;
    let number = |value: &mut Option<NumberRef>, f: &mut Visit<'_>| {
        if let Some(NumberRef::Literal(value)) = value {
            coord(value, f);
        }
    };
    // The count of stops is structure; their colors are slots, as a solid fill's is.
    if let Some(fill) = fill {
        for c in fill.colors_mut() {
            color(c, f);
        }
    }
    if let Some(c) = stroke_color {
        color(c, f);
    }
    // A width of 0 draws no stroke, which is structure, so it is not a slot.
    if matches!(stroke_width, Some(NumberRef::Literal(w)) if *w > Coord::ZERO) {
        number(stroke_width, f);
    }
    if let Some(DashRef::Literal(lengths)) = dash {
        // The count of lengths is structure, so equal structures have equal slots.
        for length in lengths {
            coord(length, f);
        }
    }
    number(dash_offset, f);
    number(corner_radius, f);
    number(start_head_size, f);
    number(end_head_size, f);
    number(size, f);
    if let Some(c) = text_color {
        color(c, f);
    }
}

/// A literal color is four slots; a palette name is structure.
fn color(value: &mut ColorRef, f: &mut Visit<'_>) {
    match value {
        ColorRef::Literal(c) => {
            let mut channels = c.rgba8();
            for channel in &mut channels {
                *channel = f(i64::from(*channel)).clamp(0, 255) as u8;
            }
            *c = Color::from_rgba8(channels[0], channels[1], channels[2], channels[3]);
        }
        ColorRef::Named(_) => {}
    }
}

fn transform(value: &mut Transform, f: &mut Visit<'_>) {
    let Transform {
        scale_x,
        scale_y,
        rotation,
        opacity,
        // Structure, not slots: adding slots would renumber those of files already saved.
        clip_left: _,
        clip_top: _,
        clip_right: _,
        clip_bottom: _,
        origin,
        pivot,
    } = value;
    ratio(scale_x, f);
    ratio(scale_y, f);
    coord(rotation, f);
    ratio(opacity, f);
    if let Some(crate::model::Origin::Fraction(x, y)) = origin {
        ratio(x, f);
        ratio(y, f);
    }
    ratios(pivot, f);
}

fn kind(value: &mut ElementKind, f: &mut Visit<'_>) {
    match value {
        // Appearance follows from `own`, whose values are the slots.
        ElementKind::Rect(Rect {
            w,
            h,
            fill: _,
            stroke: _,
            corner_radius: _,
        }) => {
            coord(w, f);
            coord(h, f);
        }
        ElementKind::Ellipse(Ellipse {
            w,
            h,
            fill: _,
            stroke: _,
        }) => {
            coord(w, f);
            coord(h, f);
        }
        ElementKind::Text(Text {
            markup: _,
            style: _,
            rich: _,
        })
        | ElementKind::Code(Code {
            source: _,
            language: _,
            theme: _,
            style: _,
            rich: _,
        })
        | ElementKind::Math(Math {
            source: _,
            style: _,
        }) => {}
        ElementKind::Image(Image {
            path: _,
            w,
            h,
            stretch: _,
        }) => {
            if let Some(w) = w {
                coord(w, f);
            }
            if let Some(h) = h {
                coord(h, f);
            }
        }
        ElementKind::Group(Group {
            direction: _,
            align,
            gap,
            reserve: _,
            w,
            h,
            padding,
            zoom,
            focus,
            zoom_clip: _,
        }) => {
            ratios(align, f);
            coord(gap, f);
            if let Some(w) = w {
                coord(w, f);
            }
            if let Some(h) = h {
                coord(h, f);
            }
            coord(padding, f);
            ratio(zoom, f);
            if let Some(focus) = focus {
                pair(focus, f);
            }
        }
        ElementKind::Path(Path {
            shape,
            fill: _,
            stroke: _,
            start_head: _,
            end_head: _,
            end,
            arrow: _,
        }) => {
            let crate::shape::Shape { closed: _, nodes } = shape;
            for node in nodes {
                let crate::shape::Node {
                    x,
                    y,
                    in_,
                    out,
                    smooth: _,
                } = node;
                coord(x, f);
                coord(y, f);
                if let Some(handle) = in_ {
                    pair(handle, f);
                }
                if let Some(handle) = out {
                    pair(handle, f);
                }
            }
            if let Some(crate::path_end::PathEnd { x, y }) = end {
                coord(x, f);
                coord(y, f);
            }
        }
        // Components never nest (FR-004): nothing inside one is a slot.
        ElementKind::Component(_) => {}
    }
}

fn element(value: &mut Element, f: &mut Visit<'_>) {
    let Element {
        id: _,
        name: _,
        placement,
        kind: k,
        style: _,
        own,
        transform: t,
        lifetime: _,
        tracks: _,
        exprs: _,
        vars: _,
        children,
    } = value;
    match placement {
        Placement::Absolute { x, y } => {
            coord(x, f);
            coord(y, f);
        }
        Placement::Auto { align } => {
            if let Some(align) = align {
                ratios(align, f);
            }
        }
    }
    transform(t, f);
    own_slots(own, f);
    kind(k, f);
    crate::style::overlay(k, own);
    for child in children {
        element(child, f);
    }
}

/// Visits every slot of `output` in the fixed order.
fn visit(output: &mut Output, f: &mut Visit<'_>) {
    // Destructured without `..`: a new field must be classed as a slot or as structure.
    let Output {
        children,
        ports,
        values,
    } = output;
    for child in children {
        element(child, f);
    }
    for port in ports {
        if let PortAt::Point { at } = &mut port.at {
            pair(at, f);
        }
    }
    // A number is a slot, in ten-thousandths like a ratio; text, bool and color are structure.
    for item in values {
        if let crate::track::Value::Number(n) = &mut item.value {
            ratio(n, f);
        }
    }
}

/// The values of every slot of `output`, in order.
pub fn slots(output: &Output) -> Vec<i64> {
    let mut values = Vec::new();
    let mut copy = output.clone();
    visit(&mut copy, &mut |v| {
        values.push(v);
        v
    });
    values
}

/// `template` with slot `slots[i]` set to `values[i]`; other slots keep the template's values.
pub fn with_slots(template: &Output, slots: &[u32], values: &[i64]) -> Output {
    let mut output = template.clone();
    let mut index = 0u32;
    let mut next = 0usize;
    visit(&mut output, &mut |v| {
        let value = if slots.get(next) == Some(&index) {
            next += 1;
            values[next - 1]
        } else {
            v
        };
        index += 1;
        value
    });
    output
}

/// Whether two outputs differ only in slot values: the same children, kinds, names, text and
/// palette colors, in the same order (FR-023).
pub fn same_structure(a: &Output, b: &Output) -> bool {
    let zeroed = |output: &Output| {
        let mut copy = output.clone();
        visit(&mut copy, &mut |_| 0);
        copy
    };
    zeroed(a) == zeroed(b)
}

// ----- Building -----

/// The output at each point of one segment, with the points.
pub struct SegmentSamples<'a> {
    pub points: &'a [TimePoint],
    /// One output per point.
    pub outputs: &'a [&'a Output],
}

/// Builds the runs of one segment (data-model.md, "ComponentBake").
///
/// A *stretch* starts at the segment start or at a step time (a jump, never blended across).
/// Within one, equal neighbours make held runs, and neighbours of the same structure make
/// blended runs that store only the slots that vary. A structure switch starts a new run.
pub fn build_segment(samples: &SegmentSamples<'_>) -> BakeSegment {
    let (points, outputs) = (samples.points, samples.outputs);
    let mut runs = Vec::new();
    let n = points.len();
    let mut i = 0;
    while i < n {
        let mut j = i + 1;
        while j < n && !matches!(points[j], TimePoint::Ms(_)) {
            j += 1;
        }
        stretch_runs(&points[i..j], &outputs[i..j], &mut runs);
        i = j;
    }
    // Equal outputs on either side of a jump stay one run.
    runs.dedup_by(|later, earlier| match (&earlier.body, &later.body) {
        (RunBody::Held { output: a }, RunBody::Held { output: b }) => a == b,
        _ => false,
    });
    BakeSegment { runs }
}

fn stretch_runs(points: &[TimePoint], outputs: &[&Output], runs: &mut Vec<OutputRun>) {
    let m = outputs.len();
    let mut idx = 0;
    while idx < m {
        // The plateau of equal outputs from `idx` to `end`.
        let mut end = idx;
        while end + 1 < m && outputs[end] == outputs[end + 1] {
            end += 1;
        }
        let next_blends = end + 1 < m && same_structure(outputs[end], outputs[end + 1]);
        if end > idx || !next_blends {
            runs.push(OutputRun {
                start: points[idx],
                body: RunBody::Held {
                    output: outputs[idx].clone(),
                },
            });
            // When a blend follows, it starts on the plateau's last point.
            idx = if next_blends { end } else { end + 1 };
            continue;
        }
        let mut k = idx + 1;
        while k + 1 < m
            && outputs[k] != outputs[k + 1]
            && same_structure(outputs[k], outputs[k + 1])
        {
            k += 1;
        }
        runs.push(OutputRun {
            start: points[idx],
            body: RunBody::Blended(blended(&outputs[idx..=k])),
        });
        idx = if k + 1 == m { m } else { k };
    }
}

/// A blended run over `outputs`, all of one structure: the first as template, and the slots
/// that differ anywhere in the run.
fn blended(outputs: &[&Output]) -> BlendedRun {
    let all: Vec<Vec<i64>> = outputs.iter().map(|o| slots(o)).collect();
    let varying: Vec<u32> = (0..all[0].len())
        .filter(|&s| all.iter().any(|values| values[s] != all[0][s]))
        .map(|s| s as u32)
        .collect();
    BlendedRun {
        template: outputs[0].clone(),
        frames: all
            .iter()
            .map(|values| varying.iter().map(|&s| values[s as usize]).collect())
            .collect(),
        slots: varying,
    }
}

/// A bake from each segment's samples.
pub fn build_bake(segments: &[SegmentSamples<'_>]) -> ComponentBake {
    ComponentBake {
        segments: segments.iter().map(build_segment).collect(),
    }
}

// ----- Reading -----

/// The time of grid frame `k`, in milliseconds from the segment start.
fn frame_ms(k: u32) -> f64 {
    f64::from(k) * 1000.0 / FRAMES_PER_SECOND
}

/// The time of point `index` of a run: the first at the run's start, then the grid frames
/// after it.
fn point_time(start: TimePoint, index: usize) -> f64 {
    match start {
        TimePoint::Frame(k) => frame_ms(k + index as u32),
        TimePoint::Ms(t) if index == 0 => f64::from(t),
        TimePoint::Ms(t) => {
            let mut k = (f64::from(t) * FRAMES_PER_SECOND / 1000.0).floor() as u32;
            while frame_ms(k) <= f64::from(t) {
                k += 1;
            }
            frame_ms(k + index as u32 - 1)
        }
    }
}

impl BakeSegment {
    /// The output at `t` milliseconds from the segment start.
    pub fn output_at(&self, t: f64) -> Option<std::borrow::Cow<'_, Output>> {
        use std::borrow::Cow;
        let run = self
            .runs
            .iter()
            .rfind(|run| run.start.ms() <= t)
            .or(self.runs.first())?;
        match &run.body {
            RunBody::Held { output } => Some(Cow::Borrowed(output)),
            RunBody::Blended(blend) => {
                let last = blend.frames.len().checked_sub(1)?;
                let mut at = 0;
                while at < last && point_time(run.start, at + 1) <= t {
                    at += 1;
                }
                if at == last || t <= point_time(run.start, at) {
                    let values = &blend.frames[at];
                    return Some(Cow::Owned(with_slots(
                        &blend.template,
                        &blend.slots,
                        values,
                    )));
                }
                let (from, to) = (point_time(run.start, at), point_time(run.start, at + 1));
                let u = ((t - from) / (to - from)).clamp(0.0, 1.0);
                let values: Vec<i64> = blend.frames[at]
                    .iter()
                    .zip(&blend.frames[at + 1])
                    .map(|(a, b)| (*a as f64 + (*b - *a) as f64 * u).round() as i64)
                    .collect();
                Some(Cow::Owned(with_slots(
                    &blend.template,
                    &blend.slots,
                    &values,
                )))
            }
        }
    }
}

impl ComponentBake {
    /// The output at a moment: segment position and milliseconds into it.
    pub fn output_at(&self, segment: usize, t: f64) -> Option<std::borrow::Cow<'_, Output>> {
        self.segments.get(segment)?.output_at(t)
    }

    /// Changes every element of the stored output, over all frames, in a way that depends only
    /// on its structure. The slots follow what `change` sets.
    pub(crate) fn map_elements(&mut self, change: &dyn Fn(&mut Element)) {
        let mapped = |output: &Output| {
            let mut output = output.clone();
            output.children.iter_mut().for_each(change);
            output
        };
        for run in self
            .segments
            .iter_mut()
            .flat_map(|segment| &mut segment.runs)
        {
            match &mut run.body {
                RunBody::Held { output } => *output = mapped(output),
                RunBody::Blended(blend) => {
                    let template = mapped(&blend.template);
                    let base = slots(&template);
                    let frames: Vec<Vec<i64>> = blend
                        .frames
                        .iter()
                        .map(|values| {
                            slots(&mapped(&with_slots(&blend.template, &blend.slots, values)))
                        })
                        .collect();
                    let varying: Vec<usize> = (0..base.len())
                        .filter(|at| frames.iter().any(|frame| frame[*at] != base[*at]))
                        .collect();
                    blend.frames = frames
                        .iter()
                        .map(|frame| varying.iter().map(|at| frame[*at]).collect())
                        .collect();
                    blend.slots = varying.iter().map(|at| *at as u32).collect();
                    blend.template = template;
                }
            }
        }
    }

    /// The stored outputs and templates, to bring their appearance up to date.
    pub(crate) fn outputs_mut(&mut self) -> impl Iterator<Item = &mut Output> {
        self.segments
            .iter_mut()
            .flat_map(|segment| &mut segment.runs)
            .map(|run| match &mut run.body {
                RunBody::Held { output } => output,
                RunBody::Blended(blend) => &mut blend.template,
            })
    }

    /// Every output stored, for ID assignment and reference checks.
    pub fn outputs(&self) -> Vec<Output> {
        let mut found = Vec::new();
        for segment in &self.segments {
            for run in &segment.runs {
                match &run.body {
                    RunBody::Held { output } => found.push(output.clone()),
                    RunBody::Blended(blend) => {
                        for values in &blend.frames {
                            found.push(with_slots(&blend.template, &blend.slots, values));
                        }
                    }
                }
            }
        }
        found
    }

    /// Whether any stored output has a top-level child named `name`.
    pub fn has_child_named(&self, name: &str) -> bool {
        self.segments.iter().flat_map(|s| &s.runs).any(|run| {
            let output = match &run.body {
                RunBody::Held { output } => output,
                RunBody::Blended(blend) => &blend.template,
            };
            output.children.iter().any(|c| c.name() == Some(name))
        })
    }

    /// Applies `f` to every stored output's children (copying, remapping IDs).
    pub fn map_children(&mut self, f: &mut dyn FnMut(&mut Element)) {
        for segment in &mut self.segments {
            for run in &mut segment.runs {
                let output = match &mut run.body {
                    RunBody::Held { output } => output,
                    RunBody::Blended(blend) => &mut blend.template,
                };
                for child in &mut output.children {
                    f(child);
                }
            }
        }
    }
}
