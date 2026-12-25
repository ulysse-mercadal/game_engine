//! What plugins can add to the tools of bones.

use editor_api::ui_kit::Icon;
use engine_api::Extensions;
use rig_types::WeightEffect;

engine_api::extension_point! {
    /// What the user can paint the weights of bones with.
    pub WeightBrushes("rig.weight_brushes"): WeightBrushKind
}

#[derive(Clone, Copy, Debug)]
pub struct WeightBrushKind {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    /// The one with the smallest number comes first.
    pub order: i32,
    pub effect: WeightEffect,
    /// Whether the user chooses a weight for it.
    pub has_weight: bool,
    /// `None` to let the user choose, see [`builds_up`](rig_types::WeightBrush::builds_up).
    pub builds_up: Option<bool>,
    /// Whether another brush becomes this one while Shift is held. Only one should.
    pub is_quick: bool,
}

/// Every brush, the first one to show first.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn weight_brushes(extensions: &Extensions) -> Vec<WeightBrushKind> {
    let all = extensions.get::<WeightBrushes>();
    let mut all: Vec<_> = all.filter_map(|brush| brush.call(|it| *it)).collect();
    all.sort_by_key(|brush| (brush.order, brush.id));
    all
}
