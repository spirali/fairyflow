//! Where an element's appearance rows get their values (feature 028, US3): the element itself or
//! its style, and the row that picks the style.

use super::*;
use crate::protocol::SelectionStyle;
use fairyflow_core::style::{BUILTIN_STYLES, builtin_style_for, is_builtin, layers, provider};

/// The members of a row that a style can give: its own, or each of its parts'.
fn styled_members<'a>(element: &Element, member: &'a str) -> Option<&'a str> {
    let closed = matches!(element.kind(), ElementKind::Path(p) if p.shape().is_closed());
    fairyflow_core::StyleProps::applies_to(member, element.kind(), closed).then_some(member)
}

/// The style an element uses: the one it names, or the built-in one of its kind.
pub(super) fn used_style(element: &Element) -> Option<&str> {
    element
        .style()
        .or_else(|| builtin_style_for(element.kind()))
}

/// Every style by name, built-in ones first, then in file order.
pub(super) fn style_names(settings: &Settings) -> Vec<String> {
    let own = settings
        .styles
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| !is_builtin(name));
    BUILTIN_STYLES
        .into_iter()
        .filter(|name| settings.style(name).is_some())
        .chain(own)
        .map(str::to_string)
        .collect()
}

/// Marks each appearance value of `element` that is neither keyed nor bound as set on the element
/// or inherited, naming the style it comes from.
pub(super) fn mark_sources(ctx: &Ctx<'_>, element: &Element, rows: &mut [PropertyRow]) {
    if !element.has_style() {
        return;
    }
    let settings = ctx.input.settings;
    let layers = layers(settings, element.style(), element.kind());
    let own = element.own().set_names();
    let from = |member: &str| provider(settings, &layers, member).map(str::to_string);
    for row in rows {
        if row.parts.is_empty() {
            let Some(member) = styled_members(element, &row.member) else {
                continue;
            };
            row.styled = true;
            if row.source == RowSource::Static && !own.contains(&member) {
                row.source = RowSource::Inherited;
                row.inherited_from = from(member);
            }
        } else {
            for part in &mut row.parts {
                let Some(member) = styled_members(element, &part.member) else {
                    continue;
                };
                part.styled = true;
                if part.source == RowSource::Static && !own.contains(&member) {
                    part.source = RowSource::Inherited;
                    part.inherited_from = from(member);
                }
            }
            if row.parts.iter().any(|part| part.styled) {
                row.styled = true;
                let (source, inherited_from) = combined(
                    row.parts
                        .iter()
                        .map(|part| (part.source, part.inherited_from.clone())),
                );
                row.source = source;
                row.inherited_from = inherited_from;
            }
        }
        row.sources = vec![row.source];
    }
}

/// The source of several values together. Values that are inherited and values set directly make
/// a value that is set, so that it can be reset; any other difference is `mixed`.
pub(super) fn combine(a: RowSource, b: RowSource) -> RowSource {
    use RowSource::{Inherited, Static};
    match (a, b) {
        _ if a == b => a,
        (Static, Inherited) | (Inherited, Static) => Static,
        _ => RowSource::Mixed,
    }
}

/// The name the panel gives inherited values that come from different styles.
const SEVERAL: &str = "several styles";

/// [`combine`] over several values, with where they are inherited from.
pub(super) fn combined(
    mut values: impl Iterator<Item = (RowSource, Option<String>)>,
) -> (RowSource, Option<String>) {
    let Some((mut source, mut from)) = values.next() else {
        return (RowSource::Static, None);
    };
    for (other, theirs) in values {
        source = combine(source, other);
        if from != theirs {
            from = Some(SEVERAL.to_string());
        }
    }
    if source != RowSource::Inherited {
        from = None;
    }
    (source, from)
}

/// The Style picker, the first row of the Style tab.
pub(super) fn picker_row(ctx: &Ctx<'_>, element: &Element) -> Option<PropertyRow> {
    let name = used_style(element)?;
    let mut options = style_names(ctx.input.settings);
    // A scene file may name a style the project does not define.
    if !options.iter().any(|o| o == name) {
        options.push(name.to_string());
    }
    let mut result = row(
        "style",
        "style",
        "style",
        RowValue::Choice {
            value: name.to_string(),
            options,
        },
    );
    result.tab = PanelTab::Style;
    result.editable = !ctx.input.playing;
    result.sources = vec![RowSource::Static];
    Some(result)
}

/// What the style actions need to know, when every selected element has a style.
pub(super) fn selection_style(elements: &[&Element]) -> Option<SelectionStyle> {
    let mut names = elements.iter().map(|element| used_style(element));
    let first = names.next()??;
    let mut name = Some(first.to_string());
    for other in names {
        if other? != first {
            name = None;
        }
    }
    Some(SelectionStyle {
        name,
        overrides: elements.iter().any(|element| !element.own().is_empty()),
    })
}
