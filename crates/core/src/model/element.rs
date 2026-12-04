//! Element.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub(crate) id: ElementId,
    /// What the user chose to call the element, unique among siblings. An element nobody named
    /// has none, and is reached by its ID.
    pub(crate) name: Option<String>,
    pub(crate) placement: Placement,
    pub(crate) kind: ElementKind,
    /// The style the element uses; `None` for the built-in style of its kind (feature 028).
    pub(crate) style: Option<String>,
    /// The appearance properties set on the element itself. The appearance fields of `kind`
    /// follow from these and the project's styles.
    pub(crate) own: StyleProps,
    pub(crate) transform: Transform,
    pub(crate) lifetime: Lifetime,
    pub(crate) tracks: BTreeMap<Property, Track>,
    /// Properties bound to expressions. A property has keys or an expression, never both.
    pub(crate) exprs: BTreeMap<PropKey, Expr>,
    /// Groups only.
    pub(crate) vars: BTreeMap<String, Variable>,
    pub(crate) children: Vec<Element>,
}

/// Visits the source of every formula in a component's output over time.
pub fn bake_formulas(bake: &ComponentBake, visit: &mut impl FnMut(&str)) {
    for output in bake.outputs() {
        for child in &output.children {
            // Components do not nest, so this goes one level down.
            child.walk(&mut |element| {
                if let ElementKind::Math(math) = &element.kind {
                    visit(&math.source);
                }
            });
        }
    }
}

/// The fields of each kind without its tag, so a file lists `kind` before the
/// position, as the first file format did.
#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum KindFields<'a> {
    Rect(&'a Rect),
    Ellipse(&'a Ellipse),
    Text(&'a Text),
    Code(&'a Code),
    Math(&'a Math),
    Image(&'a Image),
    Group(&'a Group),
    Path(&'a Path),
    Component(&'a Component),
}

#[derive(Serialize)]
pub(super) struct ElementOut<'a> {
    pub(super) id: &'a ElementId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) name: Option<&'a str>,
    pub(super) kind: &'static str,
    #[serde(flatten)]
    pub(super) placement: PlacementFile,
    #[serde(flatten)]
    pub(super) fields: KindFields<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) style: Option<&'a str>,
    #[serde(flatten)]
    pub(super) own: &'a StyleProps,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) scale_x: Option<Ratio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) scale_y: Option<Ratio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) rotation: Option<Coord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) opacity: Option<Ratio>,
    #[serde(skip_serializing_if = "is_zero_ratio")]
    pub(super) clip_left: Ratio,
    #[serde(skip_serializing_if = "is_zero_ratio")]
    pub(super) clip_top: Ratio,
    #[serde(skip_serializing_if = "is_zero_ratio")]
    pub(super) clip_right: Ratio,
    #[serde(skip_serializing_if = "is_zero_ratio")]
    pub(super) clip_bottom: Ratio,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) origin: Option<Origin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) pivot: Option<(Ratio, Ratio)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) life: Option<&'a Lifetime>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) exprs: &'a BTreeMap<PropKey, Expr>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) vars: &'a BTreeMap<String, Variable>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) tracks: &'a BTreeMap<Property, Track>,
    #[serde(skip_serializing_if = "<[Element]>::is_empty")]
    pub(super) children: &'a [Element],
}

pub(super) fn ratio_one() -> Ratio {
    Ratio::ONE
}

#[derive(Deserialize)]
pub(super) struct ElementIn {
    pub(super) id: ElementId,
    /// Written only when the user chose a name.
    #[serde(default)]
    pub(super) name: Option<String>,
    #[serde(flatten)]
    pub(super) placement: PlacementFile,
    #[serde(flatten)]
    pub(super) kind: ElementKind,
    #[serde(default)]
    pub(super) style: Option<String>,
    #[serde(flatten)]
    pub(super) own: StyleProps,
    #[serde(default = "ratio_one")]
    pub(super) scale_x: Ratio,
    #[serde(default = "ratio_one")]
    pub(super) scale_y: Ratio,
    #[serde(default)]
    pub(super) rotation: Coord,
    #[serde(default = "ratio_one")]
    pub(super) opacity: Ratio,
    #[serde(default)]
    pub(super) clip_left: Ratio,
    #[serde(default)]
    pub(super) clip_top: Ratio,
    #[serde(default)]
    pub(super) clip_right: Ratio,
    #[serde(default)]
    pub(super) clip_bottom: Ratio,
    #[serde(default)]
    pub(super) origin: Option<Origin>,
    #[serde(default = "half_pivot")]
    pub(super) pivot: (Ratio, Ratio),
    #[serde(default)]
    pub(super) life: Lifetime,
    #[serde(default)]
    pub(super) exprs: BTreeMap<PropKey, Expr>,
    #[serde(default)]
    pub(super) vars: BTreeMap<String, Variable>,
    #[serde(default)]
    pub(super) tracks: BTreeMap<Property, Track>,
    #[serde(default)]
    pub(super) children: Vec<Element>,
}

impl Serialize for Element {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let fields = match &self.kind {
            ElementKind::Rect(kind) => KindFields::Rect(kind),
            ElementKind::Ellipse(kind) => KindFields::Ellipse(kind),
            ElementKind::Text(kind) => KindFields::Text(kind),
            ElementKind::Code(kind) => KindFields::Code(kind),
            ElementKind::Math(kind) => KindFields::Math(kind),
            ElementKind::Image(kind) => KindFields::Image(kind),
            ElementKind::Group(kind) => KindFields::Group(kind),
            ElementKind::Path(kind) => KindFields::Path(kind),
            ElementKind::Component(kind) => KindFields::Component(kind),
        };
        // Free groups have always written these. Other kinds, rows and columns write what is
        // not the default.
        let always = matches!(self.kind, ElementKind::Group(_)) && !self.kind.lays_out();
        let transform = self.transform;
        ElementOut {
            id: &self.id,
            name: self.name.as_deref(),
            kind: self.kind.name(),
            placement: self.placement.clone().into(),
            fields,
            style: self.style.as_deref(),
            own: &self.own,
            scale_x: (always || transform.scale_x != Ratio::ONE).then_some(transform.scale_x),
            scale_y: (always || transform.scale_y != Ratio::ONE).then_some(transform.scale_y),
            rotation: (always || transform.rotation != Coord::ZERO).then_some(transform.rotation),
            opacity: (always || transform.opacity != Ratio::ONE).then_some(transform.opacity),
            clip_left: transform.clip_left,
            clip_top: transform.clip_top,
            clip_right: transform.clip_right,
            clip_bottom: transform.clip_bottom,
            origin: transform.origin,
            pivot: (transform.pivot != half_pivot()).then_some(transform.pivot),
            life: (!self.lifetime.is_always()).then_some(&self.lifetime),
            exprs: &self.exprs,
            vars: &self.vars,
            tracks: &self.tracks,
            children: &self.children,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Element {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Element, D::Error> {
        let file = ElementIn::deserialize(deserializer)?;
        Ok(Element {
            name: file.name,
            id: file.id,
            placement: file.placement.into(),
            kind: file.kind,
            style: file.style,
            own: file.own,
            transform: Transform {
                scale_x: file.scale_x,
                scale_y: file.scale_y,
                rotation: file.rotation,
                opacity: file.opacity,
                clip_left: file.clip_left,
                clip_top: file.clip_top,
                clip_right: file.clip_right,
                clip_bottom: file.clip_bottom,
                origin: file.origin,
                pivot: file.pivot,
            },
            lifetime: file.life,
            exprs: file.exprs,
            vars: file.vars,
            tracks: file.tracks,
            children: file.children,
        })
    }
}

impl Element {
    /// An element that looks as `kind` says: its appearance is all set on the element itself.
    pub fn new(id: ElementId, placement: Placement, kind: ElementKind) -> Element {
        let own = crate::style::own_from_kind(&kind);
        Element::linked(id, placement, kind, None, own)
    }

    /// An element with a style link: the appearance fields of `kind` are replaced by what
    /// `style`, `own` and the project's styles give once it is in a document. A style that is
    /// the built-in one of the kind is not stored.
    pub fn linked(
        id: ElementId,
        placement: Placement,
        kind: ElementKind,
        style: Option<String>,
        own: StyleProps,
    ) -> Element {
        let style = style.filter(|s| Some(s.as_str()) != crate::style::builtin_style_for(&kind));
        Element {
            name: None,
            id,
            placement,
            kind,
            style,
            own,
            transform: Transform::identity(),
            lifetime: Lifetime::default(),
            tracks: BTreeMap::new(),
            exprs: BTreeMap::new(),
            vars: BTreeMap::new(),
            children: Vec::new(),
        }
    }

    /// This element with a style that is the built-in one of its kind left out, as files and
    /// ops write it.
    pub fn with_plain_link(mut self) -> Element {
        let builtin = crate::style::builtin_style_for(&self.kind);
        self.style = self.style.filter(|s| Some(s.as_str()) != builtin);
        self
    }

    pub fn with_placement(mut self, placement: Placement) -> Element {
        self.placement = placement;
        self
    }

    pub fn with_transform(mut self, transform: Transform) -> Element {
        self.transform = transform;
        self
    }

    pub fn with_lifetime(mut self, lifetime: Lifetime) -> Element {
        self.lifetime = lifetime;
        self
    }

    pub fn with_track(mut self, property: Property, track: Track) -> Element {
        self.tracks.insert(property, track);
        self
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Element {
        self.name = Some(name.into());
        self
    }

    pub fn with_expr(mut self, key: PropKey, expr: Expr) -> Element {
        self.exprs.insert(key, expr);
        self
    }

    pub fn with_var(mut self, name: impl Into<String>, variable: Variable) -> Element {
        self.vars.insert(name.into(), variable);
        self
    }

    pub fn with_children(mut self, children: Vec<Element>) -> Element {
        self.children = children;
        self
    }

    /// A copy of the element's own fields, without its children, which are not copied at all
    /// (feature 024, FR-009b).
    pub fn without_children(&self) -> Element {
        Element {
            id: self.id,
            name: self.name.clone(),
            placement: self.placement.clone(),
            kind: self.kind.clone(),
            style: self.style.clone(),
            own: self.own.clone(),
            transform: self.transform,
            lifetime: self.lifetime.clone(),
            tracks: self.tracks.clone(),
            exprs: self.exprs.clone(),
            vars: self.vars.clone(),
            children: Vec::new(),
        }
    }

    pub fn id(&self) -> &ElementId {
        &self.id
    }
    /// The name the user chose, if any.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
    /// Names every element under this one, itself included, by its ID where it has no name. A
    /// component's generated children are addressed by their names, so each needs one.
    pub fn named_by_id(mut self) -> Element {
        if self.name.is_none() {
            self.name = Some(self.id.to_string());
        }
        self.children = self
            .children
            .into_iter()
            .map(Element::named_by_id)
            .collect();
        self
    }
    /// What to call the element where a person reads it: its name, or its ID.
    pub fn label(&self) -> std::borrow::Cow<'_, str> {
        match &self.name {
            Some(name) => std::borrow::Cow::Borrowed(name),
            None => std::borrow::Cow::Owned(self.id.to_string()),
        }
    }
    pub fn exprs(&self) -> &BTreeMap<PropKey, Expr> {
        &self.exprs
    }
    pub fn expr(&self, key: PropKey) -> Option<&Expr> {
        self.exprs.get(&key)
    }
    pub fn vars(&self) -> &BTreeMap<String, Variable> {
        &self.vars
    }
    pub fn placement(&self) -> &Placement {
        &self.placement
    }
    pub fn kind(&self) -> &ElementKind {
        &self.kind
    }
    pub fn children(&self) -> &[Element] {
        &self.children
    }
    /// The style the element names; `None` for the built-in style of its kind.
    pub fn style(&self) -> Option<&str> {
        self.style.as_deref()
    }
    /// The appearance properties set on the element itself.
    pub fn own(&self) -> &StyleProps {
        &self.own
    }
    /// Whether the element's kind has a style: shapes, paths, text and code (FR-004).
    pub fn has_style(&self) -> bool {
        crate::style::builtin_style_for(&self.kind).is_some()
    }
    pub fn transform(&self) -> &Transform {
        &self.transform
    }
    pub fn lifetime(&self) -> &Lifetime {
        &self.lifetime
    }
    pub fn tracks(&self) -> &BTreeMap<Property, Track> {
        &self.tracks
    }
    pub fn track(&self, property: Property) -> Option<&[Key]> {
        self.tracks.get(&property).map(Vec::as_slice)
    }

    /// Whether the position is animated: a track for x or y.
    pub fn has_position_track(&self) -> bool {
        self.tracks.contains_key(&Property::X) || self.tracks.contains_key(&Property::Y)
    }

    /// This element with `children` in place of its own, which are not copied.
    pub(crate) fn with_children_replaced(&self, children: Vec<Element>) -> Element {
        Element {
            id: self.id,
            name: self.name.clone(),
            placement: self.placement.clone(),
            kind: self.kind.clone(),
            style: self.style.clone(),
            own: self.own.clone(),
            transform: self.transform,
            lifetime: self.lifetime.clone(),
            tracks: self.tracks.clone(),
            exprs: self.exprs.clone(),
            vars: self.vars.clone(),
            children,
        }
    }

    /// This element and everything inside it, parents before children.
    pub fn walk(&self, visit: &mut impl FnMut(&Element)) {
        visit(self);
        for child in &self.children {
            child.walk(visit);
        }
    }

    /// Visits the source of every formula in this element and inside it, those of a
    /// component's stored output over time included (feature 031).
    pub fn walk_formulas(&self, visit: &mut impl FnMut(&str)) {
        self.walk(&mut |element| match &element.kind {
            ElementKind::Math(math) => visit(&math.source),
            ElementKind::Component(component) => {
                if let Some(bake) = &component.bake {
                    bake_formulas(bake, visit);
                }
            }
            _ => {}
        });
    }

    /// Whether this is an image of a drawing, a `.kra` file, which a copy can share or copy.
    pub fn is_drawing(&self) -> bool {
        matches!(
            &self.kind,
            ElementKind::Image(image) if image.path().to_ascii_lowercase().ends_with(".kra")
        )
    }

    pub(super) fn contains(&self, id: &ElementId) -> bool {
        &self.id == id || self.children.iter().any(|c| c.contains(id))
    }

    pub(crate) fn validate_own(&self) -> Result<(), OpError> {
        if let Some(name) = &self.name
            && !is_valid_element_name(name)
        {
            return Err(OpError::InvalidName(name.clone()));
        }
        if !self.has_style() && (self.style.is_some() || !self.own.is_empty()) {
            return Err(OpError::PropertyNotOnKind(
                "style".to_string(),
                self.kind.name().to_string(),
            ));
        }
        self.own.validate_own(&self.kind)?;
        if !self.children.is_empty() && !self.kind.can_have_children() {
            return Err(OpError::CannotHaveChildren(self.kind.name().to_string()));
        }

        if self.kind.lays_out()
            && self.children.iter().any(|c| {
                c.tracks.contains_key(&Property::X)
                    || c.tracks.contains_key(&Property::Y)
                    || [PropKey::X, PropKey::Y, PropKey::Pos]
                        .iter()
                        .any(|k| c.exprs.contains_key(k))
            })
        {
            return Err(OpError::PlacementInStack);
        }
        let shape_owner = match &self.kind {
            ElementKind::Path(p) => Some(p.shape().nodes().len()),
            _ => None,
        };
        if let (Some(track), Some(count)) = (self.tracks.get(&Property::Shape), shape_owner) {
            for key in track {
                let Some(shape) = key.v.as_shape() else {
                    continue;
                };
                if shape.nodes().len() != count {
                    return Err(OpError::ShapeMismatch(self.id.to_string()));
                }
                shape.validate()?;
            }
        }
        if let Some(property) = self.tracks.keys().find(|p| !p.applies_to(&self.kind)) {
            return Err(OpError::PropertyNotOnKind(
                property.name().to_string(),
                self.kind.name().to_string(),
            ));
        }
        self.validate_bindings()?;
        self.transform.validate()?;
        self.kind.validate()
    }
}

impl Element {
    /// Checks bindings against what the element is: keys or an expression but never both, each
    /// key applies to the kind, pairs exclude their halves, and variables sit on groups only.
    pub(crate) fn validate_bindings(&self) -> Result<(), OpError> {
        let bad = |message: &str| Err(OpError::InvalidBinding(message.to_string()));
        for (key, expr) in &self.exprs {
            if !key.applies_to(&self.kind) {
                return Err(OpError::PropertyNotOnKind(
                    key.name().to_string(),
                    self.kind.name().to_string(),
                ));
            }
            let fits = match key.value_type() {
                ValueType::Number => matches!(expr.fallback(), Value::Number(_)),
                ValueType::Color => matches!(expr.fallback(), Value::Color(_)),
                ValueType::Point => matches!(expr.fallback(), Value::Point(..)),
            };
            if !fits {
                return bad(&format!(
                    "the fallback of `{}` has the wrong type",
                    key.name()
                ));
            }
            if key
                .as_property()
                .is_some_and(|p| self.tracks.contains_key(&p))
            {
                return bad(&format!("`{}` has both keys and an expression", key.name()));
            }
        }
        let bound = |keys: &[PropKey]| keys.iter().any(|k| self.exprs.contains_key(k));
        let keyed = |props: &[Property]| props.iter().any(|p| self.tracks.contains_key(p));
        if self.exprs.contains_key(&PropKey::Pos)
            && (bound(&[PropKey::X, PropKey::Y]) || keyed(&[Property::X, Property::Y]))
        {
            return bad("`pos` excludes `x` and `y`");
        }
        if self.exprs.contains_key(&PropKey::End)
            && (bound(&[PropKey::EndX, PropKey::EndY]) || keyed(&[Property::EndX, Property::EndY]))
        {
            return bad("`end` excludes `end_x` and `end_y`");
        }
        if let ElementKind::Component(component) = &self.kind {
            if !self.vars.is_empty() {
                return bad("`vars` must be empty");
            }
            component.validate_inside(self)?;
        } else if !self.vars.is_empty() && !matches!(self.kind, ElementKind::Group(_)) {
            return bad("only groups have variables");
        }
        for name in self.vars.keys() {
            if !is_valid_element_name(name)
                || self
                    .children
                    .iter()
                    .any(|c| c.name() == Some(name.as_str()))
            {
                return Err(OpError::InvalidName(name.clone()));
            }
        }
        match (&self.transform.origin, &self.kind) {
            (Some(Origin::Start), ElementKind::Path(path)) if !path.shape().is_closed() => {}
            (Some(Origin::Start), _) => return bad("`start` is the origin of open paths only"),
            _ => {}
        }
        if self.kind.is_pinned_path() && matches!(self.placement, Placement::Auto { .. }) {
            return bad("a path with an end needs a position for its start");
        }
        Ok(())
    }
}
