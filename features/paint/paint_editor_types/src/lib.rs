//! What plugins can add to the brushes of the editor.

mod adjust;
mod circle;
mod moves;

pub use adjust::{
    Adjusted, Adjusting, Adjustment, BRUSH_KEYS, RADIUS, is_pressed, resized, resizing,
};
pub use circle::draw_circles;
pub use moves::{Move, by_press, from_press, has_release, is_drag, moves, pen_moves};

use editor_api::ui_kit::Icon;
use engine_api::Extensions;
use paint_types::{Blend, Effect, Falloff};

engine_api::extension_point! {
    /// What the user can paint with.
    pub Brushes("paint.brushes"): BrushKind
}

engine_api::extension_point! {
    /// Ways to mix the brush with the image.
    pub BlendModes("paint.blend_modes"): BlendMode
}

engine_api::extension_point! {
    /// How the brush gets weaker from its center.
    pub Falloffs("paint.falloffs"): FalloffShape
}

#[derive(Clone, Copy)]
pub struct BrushKind {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    /// The one with the smallest number comes first.
    pub order: i32,
    pub effect: Effect,
    pub reach: Reach,
    /// Whether the user chooses its color, and how it is mixed.
    pub has_color: bool,
    /// Whether it copies another place, that the user has to choose.
    pub has_source: bool,
    /// `None` to let the user choose, see
    /// [`builds_up`](paint_types::Brush::builds_up).
    pub builds_up: Option<bool>,
    /// The ones that the user finds first.
    pub defaults: BrushDefaults,
    /// Whether another brush becomes this one while Shift is held. Only one should.
    pub is_quick: bool,
}

/// How far a brush goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// What is under it.
    Circle,
    /// Everything that goes with the pixel that is clicked.
    Area,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrushDefaults {
    /// From 0 to 1.
    pub strength: f32,
    /// See [`spacing`](paint_types::Brush::spacing).
    pub spacing: f32,
}

#[derive(Clone, Copy)]
pub struct BlendMode {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// The one with the smallest number comes first, and is the one of a new brush.
    pub order: i32,
    /// Whether it changes what is opaque already.
    pub changes_color: bool,
    pub blend: Blend,
}

#[derive(Clone, Copy)]
pub struct FalloffShape {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// The one with the smallest number comes first, and is the one of a new brush.
    pub order: i32,
    pub falloff: Falloff,
}

/// Every brush, in order.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
pub fn brushes(extensions: &Extensions) -> Vec<BrushKind> {
    let all = extensions.get::<Brushes>();
    let mut all: Vec<_> = all.filter_map(|brush| brush.call(|it| *it)).collect();
    all.sort_by_key(|brush| (brush.order, brush.id));
    all
}

/// Every way to mix colors, in order.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
pub fn blend_modes(extensions: &Extensions) -> Vec<BlendMode> {
    let all = extensions.get::<BlendModes>();
    let mut all: Vec<_> = all.filter_map(|mode| mode.call(|it| *it)).collect();
    all.sort_by_key(|mode| (mode.order, mode.id));
    all
}

/// Every curve from the center to the border of a brush, in order.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
pub fn falloffs(extensions: &Extensions) -> Vec<FalloffShape> {
    let all = extensions.get::<Falloffs>();
    let mut all: Vec<_> = all.filter_map(|shape| shape.call(|it| *it)).collect();
    all.sort_by_key(|shape| (shape.order, shape.id));
    all
}
