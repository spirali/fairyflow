//! Scene.

use super::*;

#[cfg_attr(not(feature = "test-counters"), derive(Clone))]
#[derive(Debug, PartialEq, Eq)]
pub struct Scene {
    pub(crate) id: SceneId,
    pub(crate) name: String,
    pub(crate) elements: Vec<Element>,
    pub(crate) segments: Vec<Segment>,
    /// This scene's own background, or `None` for the project's.
    pub(crate) background: Option<ColorRef>,
    /// Slide variables: the outermost scope for names.
    pub(crate) vars: BTreeMap<String, Variable>,
    pub(crate) camera: SceneCamera,
}

/// The slide camera (feature 036): the whole slide magnified by `zoom` about `focus`, a point in
/// slide content coordinates drawn at the slide's centre. Both may be keyed or bound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneCamera {
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub zoom: Ratio,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<(Coord, Coord)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tracks: BTreeMap<Property, Track>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub exprs: BTreeMap<PropKey, Expr>,
}

fn one() -> Ratio {
    Ratio::ONE
}

fn is_one(ratio: &Ratio) -> bool {
    *ratio == Ratio::ONE
}

impl Default for SceneCamera {
    fn default() -> SceneCamera {
        SceneCamera {
            zoom: Ratio::ONE,
            focus: None,
            tracks: BTreeMap::new(),
            exprs: BTreeMap::new(),
        }
    }
}

impl SceneCamera {
    /// At rest: 1×, the slide centre, nothing keyed or bound. Not written to the file.
    pub fn is_default(&self) -> bool {
        *self == SceneCamera::default()
    }

    pub(crate) fn validate(&self, order: &track::SegmentOrder<'_>) -> Result<(), OpError> {
        if self.zoom.to_f64() <= 0.0 {
            return Err(OpError::InvalidValue {
                member: "zoom",
                reason: "must be greater than 0".to_string(),
            });
        }
        let camera = |name: &str| OpError::InvalidValue {
            member: "camera",
            reason: format!("the slide camera has no {name}"),
        };
        for (property, keys) in &self.tracks {
            if !matches!(property, Property::Zoom | Property::Focus) {
                return Err(camera(property.name()));
            }
            track::validate_track(*property, keys, order)?;
        }
        for (key, expr) in &self.exprs {
            if !matches!(key, PropKey::Zoom | PropKey::Focus) {
                return Err(camera(key.name()));
            }
            let typed = match key.value_type() {
                ValueType::Point => matches!(expr.fallback(), Value::Point(..)),
                _ => matches!(expr.fallback(), Value::Number(_)),
            };
            if !typed {
                return Err(OpError::InvalidKey(key.name().to_string()));
            }
            if key
                .as_property()
                .is_some_and(|p| self.tracks.contains_key(&p))
            {
                return Err(OpError::InvalidBinding(format!(
                    "`{}` has both keys and an expression",
                    key.name()
                )));
            }
        }
        Ok(())
    }
}

/// Counts clones so tests can check that hot paths don't copy whole scenes (feature 024).
#[cfg(feature = "test-counters")]
impl Clone for Scene {
    fn clone(&self) -> Scene {
        crate::counters::count_scene_clone();
        Scene {
            id: self.id.clone(),
            name: self.name.clone(),
            elements: self.elements.clone(),
            segments: self.segments.clone(),
            background: self.background.clone(),
            vars: self.vars.clone(),
            camera: self.camera.clone(),
        }
    }
}

/// The one segment of a scene that has no cues.
pub(crate) fn default_segments() -> Vec<Segment> {
    vec![Segment::new(SegmentId::new(1), None)]
}

/// The color names an element refers to: the colors set on it, keyframe values and markup span
/// colors. Colors from its style are the style's.
pub fn color_names(element: &Element, mut visit: impl FnMut(&str)) {
    element.own().color_names(&mut visit);
    let mut color = |c: Option<&ColorRef>| {
        if let Some(name) = c.and_then(ColorRef::name) {
            visit(name);
        }
    };
    match element.kind() {
        ElementKind::Text(t) => {
            if t.markup().contains("color")
                && let Ok(parsed) = t.parsed()
            {
                for run in &parsed.runs {
                    color(run.style.color.as_ref());
                }
            }
        }
        ElementKind::Code(c) => {
            if c.rich()
                && c.source().contains("color")
                && let Ok(parsed) = c.parsed()
            {
                for run in &parsed.runs {
                    color(run.style.color.as_ref());
                }
            }
        }
        _ => {}
    }
    for track in element.tracks().values() {
        for key in track {
            color(key.v.as_color());
            if let Some(gradient) = key.v.as_gradient() {
                gradient.colors().for_each(|c| color(Some(c)));
            }
        }
    }
}

impl Scene {
    pub fn new(id: SceneId, name: String, elements: Vec<Element>) -> Scene {
        Scene {
            id,
            name,
            elements,
            segments: default_segments(),
            background: None,
            vars: BTreeMap::new(),
            camera: SceneCamera::default(),
        }
    }

    pub fn camera(&self) -> &SceneCamera {
        &self.camera
    }

    pub fn with_camera(mut self, camera: SceneCamera) -> Scene {
        self.camera = camera;
        self
    }

    pub fn with_vars(mut self, vars: BTreeMap<String, Variable>) -> Scene {
        self.vars = vars;
        self
    }

    pub fn vars(&self) -> &BTreeMap<String, Variable> {
        &self.vars
    }

    pub fn with_segments(mut self, segments: Vec<Segment>) -> Scene {
        self.segments = segments;
        self
    }

    pub fn with_background(mut self, background: Option<ColorRef>) -> Scene {
        self.background = background;
        self
    }

    /// This scene's own background, or `None` when it uses the project's.
    pub fn background(&self) -> Option<&ColorRef> {
        self.background.as_ref()
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    pub fn segment_index(&self, id: &SegmentId) -> Option<usize> {
        self.segments.iter().position(|s| &s.id == id)
    }

    pub(crate) fn segment_order(&self) -> track::SegmentOrder<'_> {
        self.segments
            .iter()
            .enumerate()
            .map(|(i, s)| (&s.id, i))
            .collect()
    }

    /// Each segment's length in milliseconds: the time of its latest key, or its own length
    /// if that is later.
    pub fn durations(&self) -> Vec<u32> {
        self.latest_keys()
            .into_iter()
            .zip(&self.segments)
            .map(|(latest, s)| latest.max(s.min_ms.unwrap_or(0)))
            .collect()
    }

    /// Each segment's idle tail, `(from, to)` in milliseconds: the time after its latest key
    /// (or its start, with none) that only its own length adds. Nothing changes there, so
    /// Next plays it with no visible effect before reaching the cue. `None` when it has none.
    pub fn idle_tails(&self) -> Vec<Option<(u32, u32)>> {
        self.latest_keys()
            .into_iter()
            .zip(&self.segments)
            .map(|(latest, s)| {
                s.min_ms
                    .filter(|&length| length > latest)
                    .map(|length| (latest, length))
            })
            .collect()
    }

    /// The time of each segment's latest key, of any element, variable or component parameter,
    /// or 0.
    fn latest_keys(&self) -> Vec<u32> {
        let order = self.segment_order();
        let mut durations = vec![0; self.segments.len()];
        let mut stretch = |keys: &[Key]| {
            for key in keys {
                if let Some(&index) = order.get(&key.seg) {
                    durations[index] = durations[index].max(key.at);
                }
            }
        };
        for var in self.vars.values() {
            if let VarValue::Keys(keys) = &var.value {
                stretch(keys);
            }
        }
        for keys in self.camera.tracks.values() {
            stretch(keys);
        }
        self.walk(&mut |e| {
            for keys in e.tracks.values() {
                stretch(keys);
            }
            for var in e.vars.values() {
                if let VarValue::Keys(keys) = &var.value {
                    stretch(keys);
                }
            }
            // A component's keyed parameters animate it like any other key.
            if let ElementKind::Component(component) = &e.kind {
                for param in &component.params {
                    if let ParamValue::Scalar(VarValue::Keys(keys)) = &param.value {
                        stretch(keys);
                    }
                }
            }
        });
        durations
    }

    /// A segment ID no segment has.
    pub fn next_segment_id(&self) -> SegmentId {
        let highest = self
            .segments
            .iter()
            .map(|s| s.id.number())
            .max()
            .unwrap_or(0);
        SegmentId::new(highest + 1)
    }

    /// The first and last segment an element's lifetime covers, as indices.
    pub fn lifetime_range(&self, lifetime: &Lifetime) -> (usize, usize) {
        let index = |id: &Option<SegmentId>, fallback: usize| {
            id.as_ref()
                .and_then(|id| self.segment_index(id))
                .unwrap_or(fallback)
        };
        (
            index(&lifetime.from, 0),
            index(&lifetime.to, self.segments.len().saturating_sub(1)),
        )
    }

    pub fn id(&self) -> &SceneId {
        &self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }

    /// The first color name in this scene that is no color constant.
    pub fn unknown_color(&self, constants: &[(String, ConstValue)]) -> Option<String> {
        let defined = |name: &str| {
            constants
                .iter()
                .any(|(n, value)| n == name && value.color().is_some())
        };
        let mut found = self
            .background
            .as_ref()
            .and_then(ColorRef::name)
            .filter(|n| !defined(n))
            .map(str::to_string);
        self.walk(&mut |element| {
            if found.is_none() {
                color_names(element, |name| {
                    if found.is_none() && !defined(name) {
                        found = Some(name.to_string());
                    }
                });
            }
        });
        found
    }

    /// This scene with every element's appearance worked out from its style link and
    /// `settings`, as it is in a document with them: a scene just read from a file has none.
    pub fn with_appearance(mut self, settings: &Settings) -> Scene {
        self.materialize(settings);
        self
    }

    /// Brings every element's appearance up to date with its style link and `settings`.
    pub(crate) fn materialize(&mut self, settings: &Settings) {
        for element in &mut self.elements {
            crate::style::materialize_tree(settings, element);
        }
    }

    /// Every element in the scene, parents before children.
    pub fn walk(&self, visit: &mut impl FnMut(&Element)) {
        for element in &self.elements {
            element.walk(visit);
        }
    }

    /// Finds an element anywhere in the tree.
    pub fn element(&self, id: &ElementId) -> Option<&Element> {
        fn find<'a>(elements: &'a [Element], id: &ElementId) -> Option<&'a Element> {
            elements.iter().find_map(|e| {
                if &e.id == id {
                    Some(e)
                } else {
                    find(&e.children, id)
                }
            })
        }
        find(&self.elements, id)
    }

    pub(crate) fn element_mut(&mut self, id: &ElementId) -> Result<&mut Element, OpError> {
        fn find<'a>(elements: &'a mut [Element], id: &ElementId) -> Option<&'a mut Element> {
            elements.iter_mut().find_map(|e| {
                if &e.id == id {
                    Some(e)
                } else {
                    find(&mut e.children, id)
                }
            })
        }
        find(&mut self.elements, id).ok_or_else(|| OpError::UnknownElement(id.to_string()))
    }

    /// The element containing `id`, or `None` at the top level, plus its index there.
    pub fn locate(&self, id: &ElementId) -> Option<(Option<&Element>, usize)> {
        fn find<'a>(
            parent: Option<&'a Element>,
            elements: &'a [Element],
            id: &ElementId,
        ) -> Option<(Option<&'a Element>, usize)> {
            if let Some(index) = elements.iter().position(|e| &e.id == id) {
                return Some((parent, index));
            }
            elements.iter().find_map(|e| find(Some(e), &e.children, id))
        }
        find(None, &self.elements, id)
    }

    /// The list holding the children of `parent`, or the top level.
    pub(crate) fn children_mut(
        &mut self,
        parent: Option<&ElementId>,
    ) -> Result<&mut Vec<Element>, OpError> {
        match parent {
            None => Ok(&mut self.elements),
            Some(id) => {
                let element = self.element_mut(id)?;
                if element.kind.can_have_children() {
                    Ok(&mut element.children)
                } else {
                    Err(OpError::CannotHaveChildren(element.kind.name().to_string()))
                }
            }
        }
    }

    /// Whether `inner` is `outer` or inside it.
    pub fn is_within(&self, inner: &ElementId, outer: &ElementId) -> bool {
        self.element(outer).is_some_and(|e| e.contains(inner))
    }

    /// The variables of a group, or of the slide when `owner` is `None`.
    pub(crate) fn vars_mut(
        &mut self,
        owner: Option<&ElementId>,
    ) -> Result<&mut BTreeMap<String, Variable>, OpError> {
        match owner {
            None => Ok(&mut self.vars),
            Some(id) => {
                let element = self.element_mut(id)?;
                if matches!(element.kind, ElementKind::Group(_)) {
                    Ok(&mut element.vars)
                } else {
                    Err(OpError::InvalidBinding("only groups have variables".into()))
                }
            }
        }
    }

    /// Checks that no variable of a scope shares a name with one of its children.
    pub(crate) fn validate_scope_names(&self, owner: Option<&ElementId>) -> Result<(), OpError> {
        let (siblings, vars) = match owner.and_then(|id| self.element(id)) {
            Some(group) => (&group.children, &group.vars),
            None => (&self.elements, &self.vars),
        };
        check_sibling_names(siblings, vars)
    }

    /// Whether a sibling of `parent`'s children (or a top-level element) other than `except`
    /// is already called `name`, or a variable of that scope is.
    pub(crate) fn name_taken(
        &self,
        parent: Option<&ElementId>,
        name: &str,
        except: Option<&ElementId>,
    ) -> bool {
        let (siblings, vars) = match parent.and_then(|id| self.element(id)) {
            Some(group) => (&group.children, &group.vars),
            None => (&self.elements, &self.vars),
        };
        vars.contains_key(name)
            || siblings
                .iter()
                .any(|e| e.name() == Some(name) && Some(&e.id) != except)
    }

    /// Checks that the expressions form no cycle. A scene without expressions or variables
    /// has nothing to check.
    pub(crate) fn validate_relations(&self) -> Result<(), OpError> {
        let mut any = !self.vars.is_empty();
        self.walk(&mut |e| any |= !e.exprs.is_empty() || !e.vars.is_empty());
        if !any {
            return Ok(());
        }
        match eval::find_cycle(self) {
            None => Ok(()),
            Some(path) => Err(OpError::ReferenceCycle(path)),
        }
    }

    pub(crate) fn validate_lifetime(&self, lifetime: &Lifetime) -> Result<(), OpError> {
        for id in [&lifetime.from, &lifetime.to].into_iter().flatten() {
            if self.segment_index(id).is_none() {
                return Err(OpError::UnknownSegment(id.to_string()));
            }
        }
        let (first, last) = self.lifetime_range(lifetime);
        if first > last {
            return Err(OpError::LifetimeOutOfOrder);
        }
        Ok(())
    }

    pub(super) fn validate_segments(&self) -> Result<(), OpError> {
        let Some(last) = self.segments.last() else {
            return Err(OpError::LastSegment);
        };
        if last.cue.is_some() {
            return Err(OpError::CueOnLastSegment);
        }
        let mut ids = HashSet::new();
        let mut cues: HashMap<&str, ()> = HashMap::new();
        for segment in &self.segments {
            if !ids.insert(&segment.id) {
                return Err(OpError::DuplicateSegment(segment.id.to_string()));
            }
            if let Some(cue) = &segment.cue {
                if !markup::is_identifier(cue) {
                    return Err(OpError::InvalidName(cue.clone()));
                }
                if cues.insert(cue, ()).is_some() {
                    return Err(OpError::NameCollision(cue.clone()));
                }
            }
        }
        Ok(())
    }

    pub(super) fn validate_timing(&self) -> Result<(), OpError> {
        let order = self.segment_order();
        let mut problem = Ok(());
        self.walk(&mut |e| {
            if problem.is_err() {
                return;
            }
            problem = self.validate_lifetime(&e.lifetime);
            for (property, keys) in &e.tracks {
                if problem.is_ok() {
                    problem = track::validate_track(*property, keys, &order);
                }
            }
        });
        problem
    }

    /// Checks everything a scene must satisfy, independent of the project.
    pub fn validate(&self) -> Result<(), OpError> {
        self.validate_structure()?;
        self.validate_relations()
    }

    /// Everything except the check for cycles among expressions. A file with a cycle still
    /// loads: the cycle is a diagnostic and the fallbacks are used (FR-041).
    pub fn validate_structure(&self) -> Result<(), OpError> {
        if !is_valid_scene_name(&self.name) {
            return Err(OpError::InvalidName(self.name.clone()));
        }
        let mut seen = HashSet::new();
        let mut problem = Ok(());
        self.walk(&mut |e| {
            if problem.is_err() {
                return;
            }
            problem = e.validate_own();
            if problem.is_ok() && !seen.insert(e.id) {
                problem = Err(OpError::NameCollision(e.id.to_string()));
            }
            if problem.is_ok() {
                problem = check_sibling_names(&e.children, &e.vars);
            }
        });
        problem?;
        check_sibling_names(&self.elements, &self.vars)?;
        self.validate_segments()?;
        self.validate_timing()?;
        let order = self.segment_order();
        for variable in self.vars.values() {
            variable.validate(&order)?;
        }
        self.camera.validate(&order)?;
        let mut problem = Ok(());
        self.walk(&mut |e| {
            for variable in e.vars.values() {
                if problem.is_ok() {
                    problem = variable.validate(&order);
                }
            }
            if let ElementKind::Component(component) = &e.kind {
                for param in &component.params {
                    if problem.is_ok() {
                        problem = param.validate(&order);
                    }
                }
                if problem.is_ok()
                    && let Some(bake) = &component.bake
                    && bake.segments.len() != self.segments.len()
                {
                    problem = Err(OpError::InvalidBinding(
                        "a component bake needs one entry per scene segment".to_string(),
                    ));
                }
            }
        });
        problem?;
        crate::component::validate_scopes(self)?;
        Ok(())
    }
}

/// Names among siblings, and against the variables of the same scope, must be unique.
pub(super) fn check_sibling_names(
    siblings: &[Element],
    vars: &BTreeMap<String, Variable>,
) -> Result<(), OpError> {
    let mut names = HashSet::new();
    for sibling in siblings {
        let Some(name) = sibling.name() else { continue };
        if !names.insert(name) || vars.contains_key(name) {
            return Err(OpError::NameCollision(name.to_string()));
        }
    }
    Ok(())
}
