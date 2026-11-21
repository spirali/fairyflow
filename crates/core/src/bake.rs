//! Baking (feature 021): the results of the functions an expression calls, recorded per call
//! site on the 30 fps grid, so Play, Present and the player run no Python.
//!
//! `bake_scene` runs the real evaluator at every grid frame of every segment (and at every
//! step-key time) with a recording `Calls` around the live one. `BakedCalls` answers calls from
//! the result, by site and moment. Core stays free of Python: both are plain data and traits.

use crate::color::Color;
use crate::eval::{CallSite, Calls, Measurer, Moment, Place, Reader, SiteOwner, run_entries};
use crate::expr::{EvalValue, Problem};
use crate::ids::{ElementId, SceneId};
use crate::model::{Element, Scene, Settings, VarValue};
use crate::timeline::FRAMES_PER_SECOND;
use crate::track::{Ease, Key};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// A value a function gave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BakedValue {
    Number(f64),
    Point(f64, f64),
    Color(Color),
    Bool(bool),
    Str(String),
}

impl BakedValue {
    fn from_eval(value: &EvalValue) -> Option<BakedValue> {
        Some(match value {
            EvalValue::Number(n) => BakedValue::Number(*n),
            EvalValue::Point(x, y) => BakedValue::Point(*x, *y),
            EvalValue::Color(c) => BakedValue::Color(*c),
            EvalValue::Bool(b) => BakedValue::Bool(*b),
            EvalValue::Str(s) => BakedValue::Str(s.clone()),
            _ => return None,
        })
    }

    fn to_eval(&self) -> EvalValue {
        match self {
            BakedValue::Number(n) => EvalValue::Number(*n),
            BakedValue::Point(x, y) => EvalValue::Point(*x, *y),
            BakedValue::Color(c) => EvalValue::Color(*c),
            BakedValue::Bool(b) => EvalValue::Bool(*b),
            BakedValue::Str(s) => EvalValue::Str(s.clone()),
        }
    }

    /// Equal to the bit, as the cache compares (FR-020).
    fn same(&self, other: &BakedValue) -> bool {
        match (self, other) {
            (BakedValue::Number(a), BakedValue::Number(b)) => a.to_bits() == b.to_bits(),
            (BakedValue::Point(ax, ay), BakedValue::Point(bx, by)) => {
                ax.to_bits() == bx.to_bits() && ay.to_bits() == by.to_bits()
            }
            (a, b) => a == b,
        }
    }

    /// Numbers, points and colors blend between frames; bools and strings only hold.
    fn blends_with(&self, other: &BakedValue) -> bool {
        matches!(
            (self, other),
            (BakedValue::Number(_), BakedValue::Number(_))
                | (BakedValue::Point(..), BakedValue::Point(..))
                | (BakedValue::Color(_), BakedValue::Color(_))
        )
    }

    fn blend(&self, to: &BakedValue, u: f64) -> BakedValue {
        let mix = |a: f64, b: f64| a + (b - a) * u;
        match (self, to) {
            (BakedValue::Number(a), BakedValue::Number(b)) => BakedValue::Number(mix(*a, *b)),
            (BakedValue::Point(ax, ay), BakedValue::Point(bx, by)) => {
                BakedValue::Point(mix(*ax, *bx), mix(*ay, *by))
            }
            (BakedValue::Color(a), BakedValue::Color(b)) if a != b => {
                let (from, to) = (a.rgba8(), b.rgba8());
                let channel = |i: usize| mix(f64::from(from[i]), f64::from(to[i])).round() as u8;
                BakedValue::Color(Color::from_rgba8(
                    channel(0),
                    channel(1),
                    channel(2),
                    channel(3),
                ))
            }
            _ => self.clone(),
        }
    }
}

/// When a run starts: on a grid frame, or at an exact millisecond (a step key's time).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimePoint {
    Frame(u32),
    Ms(u32),
}

/// The time of grid frame `k`, in milliseconds from the segment start.
fn frame_ms(k: u32) -> f64 {
    f64::from(k) * 1000.0 / FRAMES_PER_SECOND
}

impl TimePoint {
    pub fn ms(self) -> f64 {
        match self {
            TimePoint::Frame(k) => frame_ms(k),
            TimePoint::Ms(t) => f64::from(t),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    /// One value, from the start until the next run starts.
    Held,
    /// One value per grid point from the start; blended between them. When the next run starts
    /// on a frame, the last value is that frame's, so the blend reaches it.
    Interpolated,
    /// The call was not made here (a branch not taken). No values.
    Absent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub start: TimePoint,
    pub kind: RunKind,
    pub values: Vec<BakedValue>,
}

/// The runs of one segment, ordered by start.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BakedSegment {
    pub runs: Vec<Run>,
}

/// One call site's results, one entry per scene segment.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BakedSite {
    pub segments: Vec<BakedSegment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BakedScene {
    pub scene: SceneId,
    /// What the scene looked like when baked; the server keeps it to know when to bake again.
    pub revision: u64,
    /// Each function called, with the host's generation when it was baked.
    pub generations: BTreeMap<String, u64>,
    #[serde(with = "site_list")]
    pub sites: BTreeMap<CallSite, BakedSite>,
}

/// Sites are written as a list of pairs, since JSON keys must be strings. The order is the
/// map's, so the bytes are the same every time.
mod site_list {
    use super::{BakedSite, CallSite};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S: Serializer>(
        map: &BTreeMap<CallSite, BakedSite>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        map.iter().collect::<Vec<_>>().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<CallSite, BakedSite>, D::Error> {
        Ok(Vec::<(CallSite, BakedSite)>::deserialize(deserializer)?
            .into_iter()
            .collect())
    }
}

/// Something that would fail export, and so stops Play and Present (FR-022, FR-029).
#[derive(Debug, Clone, PartialEq)]
pub struct BakeFailure {
    pub segment: usize,
    /// The first moment in the segment where it happened, in milliseconds.
    pub ms: f64,
    /// Names from the top: `card.title`; empty for the slide's variables.
    pub element_path: String,
    pub property: String,
    pub problem: Problem,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BakeReport {
    /// One entry for each property and problem in each segment, at its first moment.
    pub failures: Vec<BakeFailure>,
    /// How many calls reached the host (those a cache answered count too).
    pub calls: usize,
}

// ----- Baking -----

/// Wraps the live host and writes down what it answers.
struct Recorder<'a> {
    inner: &'a dyn Calls,
    log: RefCell<Vec<(CallSite, BakedValue)>>,
    count: Cell<usize>,
}

impl Calls for Recorder<'_> {
    fn call(
        &self,
        site: &CallSite,
        name: &str,
        args: &[EvalValue],
        moment: Moment,
        reader: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        self.count.set(self.count.get() + 1);
        let result = self.inner.call(site, name, args, moment, reader);
        if let Ok(value) = &result
            && let Some(baked) = BakedValue::from_eval(value)
        {
            self.log.borrow_mut().push((site.clone(), baked));
        }
        result
    }

    fn has(&self, name: &str) -> bool {
        self.inner.has(name)
    }

    fn generation(&self) -> u64 {
        self.inner.generation()
    }
}

/// The bindings of the scene that call functions, and the names called.
fn call_entries(scene: &Scene) -> (Vec<SiteOwner>, BTreeSet<String>) {
    let mut entries = Vec::new();
    let mut names = BTreeSet::new();
    let mut note = |expr: &crate::Expr| {
        let mut found = false;
        expr.ast().walk(&mut |node| {
            if let crate::expr::Node::Call(callee, _) = &node.node
                && let Some(name) = crate::expr::interp::is_external_call(callee)
            {
                names.insert(name.to_string());
                found = true;
            }
        });
        found
    };
    for (name, variable) in scene.vars() {
        if let VarValue::Expr(expr) = &variable.value
            && note(expr)
        {
            entries.push(SiteOwner::Var(None, name.clone()));
        }
    }
    scene.walk(&mut |element: &Element| {
        for (key, expr) in element.exprs() {
            if note(expr) {
                entries.push(SiteOwner::Prop(element.id().clone(), *key));
            }
        }
        for (name, variable) in element.vars() {
            if let VarValue::Expr(expr) = &variable.value
                && note(expr)
            {
                entries.push(SiteOwner::Var(Some(element.id().clone()), name.clone()));
            }
        }
    });
    (entries, names)
}

/// Whether any binding in the scene calls a function, so the scene needs a bake to play.
pub fn has_calls(scene: &Scene) -> bool {
    !call_entries(scene).0.is_empty()
}

/// The times, in milliseconds from the segment start, at which a `Step` key changes a value.
fn step_times(scene: &Scene, segment: usize) -> BTreeSet<u32> {
    let id = scene.segments()[segment].id();
    let mut times = BTreeSet::new();
    let mut collect = |keys: &[Key]| {
        for key in keys {
            if key.ease == Ease::Step && key.seg == *id {
                times.insert(key.at);
            }
        }
    };
    scene.walk(&mut |element: &Element| {
        for track in element.tracks().values() {
            collect(track);
        }
        for variable in element.vars().values() {
            if let VarValue::Keys(track) = &variable.value {
                collect(track);
            }
        }
    });
    for variable in scene.vars().values() {
        if let VarValue::Keys(track) = &variable.value {
            collect(track);
        }
    }
    times
}

/// The grid and step times of one segment, in order.
fn segment_points(duration: u32, steps: &BTreeSet<u32>) -> Vec<TimePoint> {
    // Frame `k` is at k * 1000 / 30 ms; the last frame is the first at or after the end.
    let frames = (u64::from(duration) * 30).div_ceil(1000) as u32;
    let mut points: Vec<TimePoint> = (0..=frames)
        .filter(|k| {
            // A step key's own time replaces the frame at the same instant.
            let exact = (u64::from(*k) * 1000) % 30 == 0;
            !(exact && steps.contains(&((u64::from(*k) * 1000 / 30) as u32)))
        })
        .map(TimePoint::Frame)
        .collect();
    points.extend(
        steps
            .iter()
            .filter(|t| **t <= duration)
            .map(|t| TimePoint::Ms(*t)),
    );
    points.sort_by(|a, b| a.ms().total_cmp(&b.ms()));
    points
}

fn path_of(scene: &Scene, id: &ElementId) -> String {
    fn find(elements: &[Element], id: &ElementId, path: &mut Vec<String>) -> bool {
        for element in elements {
            path.push(element.name().to_string());
            if element.id() == id || find(element.children(), id, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut path = Vec::new();
    if find(scene.elements(), id, &mut path) {
        path.join(".")
    } else {
        id.to_string()
    }
}

/// Bakes `scene`: every call to a function, at every grid frame and step time of every segment.
/// Never stops at a failure; the report lists them all.
pub fn bake_scene<M: Measurer>(
    scene: &Scene,
    settings: &Settings,
    measurer: &M,
    calls: &dyn Calls,
    place: &Place,
    progress: &mut dyn FnMut(usize, usize),
) -> (BakedScene, BakeReport) {
    let (entries, names) = call_entries(scene);
    let generation = calls.generation();
    let mut baked = BakedScene {
        scene: scene.id().clone(),
        revision: 0,
        generations: names.into_iter().map(|n| (n, generation)).collect(),
        sites: BTreeMap::new(),
    };
    let mut report = BakeReport::default();
    if entries.is_empty() {
        return (baked, report);
    }
    let durations = scene.durations();
    let segment_count = scene.segments().len();
    let plan: Vec<Vec<TimePoint>> = (0..segment_count)
        .map(|s| segment_points(durations[s], &step_times(scene, s)))
        .collect();
    let total: usize = plan.iter().map(Vec::len).sum();
    let mut done = 0;
    let recorder = Recorder {
        inner: calls,
        log: RefCell::new(Vec::new()),
        count: Cell::new(0),
    };
    for (segment, points) in plan.iter().enumerate() {
        // Per site, its value at each point of this segment.
        let mut seen: BTreeMap<CallSite, Vec<Option<BakedValue>>> = BTreeMap::new();
        let mut failed: BTreeSet<(String, String, String)> = BTreeSet::new();
        for (index, point) in points.iter().enumerate() {
            let moment = Moment {
                segment,
                t: point.ms(),
            };
            let problems = run_entries(
                scene, settings, measurer, &recorder, place, moment, &entries,
            );
            for (site, value) in recorder.log.borrow_mut().drain(..) {
                seen.entry(site).or_insert_with(|| vec![None; points.len()])[index] = Some(value);
            }
            for (owner, problem) in problems {
                let (element_path, property) = match &owner {
                    SiteOwner::Prop(id, key) => (path_of(scene, id), key.name().to_string()),
                    SiteOwner::Var(Some(id), name) => (path_of(scene, id), format!("vars.{name}")),
                    SiteOwner::Var(None, name) => (String::new(), format!("vars.{name}")),
                };
                if failed.insert((element_path.clone(), property.clone(), problem.to_string())) {
                    report.failures.push(BakeFailure {
                        segment,
                        ms: point.ms(),
                        element_path,
                        property,
                        problem,
                    });
                }
            }
            done += 1;
            progress(done, total);
        }
        for (site, values) in seen {
            let entry = baked.sites.entry(site).or_insert_with(|| BakedSite {
                segments: vec![BakedSegment::default(); segment_count],
            });
            entry.segments[segment] = BakedSegment {
                runs: build_runs(points, &values),
            };
        }
    }
    report.calls = recorder.count.get();
    (baked, report)
}

/// Turns a site's value at each point into runs (data-model.md, "Baked timeline").
///
/// A *stretch* is a run of points with values, from a jump (a step time), a gap or the start.
/// Within one, equal neighbours make held runs and differing numbers, points and colors make
/// interpolated runs. Bools and strings only ever hold. A step time starts a stretch of its own
/// and the value before it is not blended into it.
fn build_runs(points: &[TimePoint], values: &[Option<BakedValue>]) -> Vec<Run> {
    let mut runs = Vec::new();
    let n = points.len();
    let mut i = 0;
    while i < n {
        if values[i].is_none() {
            let mut j = i;
            while j < n && values[j].is_none() {
                j += 1;
            }
            runs.push(Run {
                start: points[i],
                kind: RunKind::Absent,
                values: Vec::new(),
            });
            i = j;
            continue;
        }
        let mut j = i + 1;
        while j < n && values[j].is_some() && !matches!(points[j], TimePoint::Ms(_)) {
            j += 1;
        }
        stretch_runs(&points[i..j], &values[i..j], &mut runs);
        i = j;
    }
    runs
}

fn stretch_runs(points: &[TimePoint], values: &[Option<BakedValue>], runs: &mut Vec<Run>) {
    let q: Vec<&BakedValue> = values.iter().flatten().collect();
    let m = q.len();
    let mut idx = 0;
    while idx < m {
        // The plateau of equal values from `idx` to `end`.
        let mut end = idx;
        while end + 1 < m && q[end].same(q[end + 1]) {
            end += 1;
        }
        let next_blends = end + 1 < m && q[end].blends_with(q[end + 1]);
        if end > idx || !next_blends {
            runs.push(Run {
                start: points[idx],
                kind: RunKind::Held,
                values: vec![q[idx].clone()],
            });
            // When a blend follows, it starts on the plateau's last point.
            idx = if next_blends { end } else { end + 1 };
            continue;
        }
        let mut k = idx + 1;
        while k + 1 < m && q[k].blends_with(q[k + 1]) && !q[k].same(q[k + 1]) {
            k += 1;
        }
        runs.push(Run {
            start: points[idx],
            kind: RunKind::Interpolated,
            values: q[idx..=k].iter().map(|v| (*v).clone()).collect(),
        });
        idx = if k + 1 == m { m } else { k };
    }
}

// ----- Playing from a bake -----

/// Answers calls from a bake, by site and moment, ignoring the arguments.
pub struct BakedCalls<'a> {
    pub baked: &'a BakedScene,
}

/// The time of each value of an interpolated run: the first at the run's start, then the grid
/// frames after it.
fn value_time(run: &Run, index: usize) -> f64 {
    match run.start {
        TimePoint::Frame(k) => frame_ms(k + index as u32),
        TimePoint::Ms(t) if index == 0 => f64::from(t),
        TimePoint::Ms(t) => {
            // The first frame strictly after `t`.
            let mut k = (f64::from(t) * FRAMES_PER_SECOND / 1000.0).floor() as u32;
            while frame_ms(k) <= f64::from(t) {
                k += 1;
            }
            frame_ms(k + index as u32 - 1)
        }
    }
}

impl BakedSegment {
    /// The value at `t` milliseconds from the segment start, if the site was called there.
    pub fn value_at(&self, t: f64) -> Option<BakedValue> {
        let run = self
            .runs
            .iter()
            .rfind(|run| run.start.ms() <= t)
            .or(self.runs.first())?;
        match run.kind {
            RunKind::Absent => None,
            RunKind::Held => run.values.first().cloned(),
            RunKind::Interpolated => {
                let last = run.values.len() - 1;
                let mut at = 0;
                while at < last && value_time(run, at + 1) <= t {
                    at += 1;
                }
                if at == last {
                    return Some(run.values[last].clone());
                }
                let (from, to) = (value_time(run, at), value_time(run, at + 1));
                let u = ((t - from) / (to - from)).clamp(0.0, 1.0);
                Some(run.values[at].blend(&run.values[at + 1], u))
            }
        }
    }
}

impl Calls for BakedCalls<'_> {
    fn call(
        &self,
        site: &CallSite,
        name: &str,
        _: &[EvalValue],
        moment: Moment,
        _: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        self.baked
            .sites
            .get(site)
            .and_then(|s| s.segments.get(moment.segment))
            .and_then(|segment| segment.value_at(moment.t))
            .map(|value| value.to_eval())
            .ok_or_else(|| Problem::MissingFunction(name.to_string()))
    }

    fn has(&self, name: &str) -> bool {
        self.baked.generations.contains_key(name)
    }
}
