//! What plugins can add to the tools that sculpt.

use editor_api::ui_kit::Icon;
use engine_api::Extensions;
use sculpt_types::{Reach, SculptEffect};

engine_api::extension_point! {
    /// What the user can sculpt with.
    pub SculptBrushes("sculpt.brushes"): SculptBrushKind
}

#[derive(Clone, Copy, Debug)]
pub struct SculptBrushKind {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// What it does, in a few words.
    pub help: &'static str,
    pub icon: Icon,
    pub family: BrushFamily,
    /// The one with the smallest number comes first in its family.
    pub order: i32,
    pub effect: SculptEffect,
    pub reach: Reach,
    /// See [`passes`](sculpt_types::SculptBrush::passes).
    pub passes: u32,
    /// See [`settles`](sculpt_types::SculptBrush::settles).
    pub settles: bool,
    /// The names of what it does and of the opposite, if it can do both.
    pub ways: Option<[&'static str; 2]>,
    /// What the user finds first.
    pub defaults: SculptDefaults,
    /// Whether another brush becomes this one while Shift is held. Only one should.
    pub is_quick: bool,
}

/// Brushes that are shown together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrushFamily {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// The one with the smallest number comes first.
    pub order: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptDefaults {
    /// From 0 to 1.
    pub strength: f32,
    /// Between two times that the brush touches the surface, as a part of its width.
    pub spacing: f32,
    /// Id of how it gets weaker from its center. Empty for the first one.
    pub falloff: &'static str,
}

/// Every brush, by family, the first one to show first.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn sculpt_brushes(extensions: &Extensions) -> Vec<SculptBrushKind> {
    let all = extensions.get::<SculptBrushes>();
    let mut all: Vec<_> = all.filter_map(|brush| brush.call(|it| *it)).collect();
    all.sort_by_key(|brush| (brush.family.order, brush.family.id, brush.order, brush.id));
    all
}
