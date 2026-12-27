use editor_api::ui_kit::Icon;
use engine_api::Extensions;
use glam::Vec3;
use modeling_types::Sculpture;
use sculpt_types::{FilterEffect, FilterWay};

engine_api::extension_point! {
    /// What changes the shape or the colors of a whole sculpture, as much as the user moves the mouse.
    pub SculptFilters("sculpt.filters"): SculptFilterKind
}

/// Finds where a filter brings each vertex. If that needs something that is not there, such as a modifier, it is a sentence
/// that says so, to translate.
pub type FilterGoals = fn(&Sculpture) -> Result<Vec<Vec3>, &'static str>;

/// A change of a whole surface that is more or less strong, such as smoothing it.
#[derive(Clone, Copy, Debug)]
pub struct SculptFilterKind {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// What it does, in a few words.
    pub help: &'static str,
    pub icon: Icon,
    /// The one with the smallest number comes first.
    pub order: i32,
    /// Whether it is done around the pivot.
    pub uses_pivot: bool,
    pub way: FilterWay,
    /// Finds where the vertices [should be](sculpt_types::FilterInput::goals), for an effect that brings them there.
    pub goals: Option<FilterGoals>,
    pub effect: FilterEffect,
}

impl SculptFilterKind {
    /// Whether it does the opposite below 0.
    pub fn goes_both_ways(&self) -> bool {
        self.way != FilterWay::ByPasses
    }

    /// Whether it changes the colors, and not the shape.
    pub fn changes_colors(&self) -> bool {
        matches!(self.effect, FilterEffect::Color(_))
    }
}

/// Every filter, the first one to show first.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn sculpt_filters(extensions: &Extensions) -> Vec<SculptFilterKind> {
    let all = extensions.get::<SculptFilters>();
    let mut all: Vec<_> = all.filter_map(|filter| filter.call(|it| *it)).collect();
    all.sort_by_key(|it| (it.order, it.id));
    all
}
