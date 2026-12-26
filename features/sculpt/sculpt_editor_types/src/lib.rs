//! What plugins can add to the tools that sculpt.

use editor_api::egui::KeyboardShortcut;
use editor_api::ui_kit::Icon;
use engine_api::Extensions;
use sculpt_types::{
    Dab, Footprint, MaskEffect, MaskInput, Reach, SculptEffect, SculptPlane, SculptSample,
};

engine_api::extension_point! {
    /// What the user can sculpt with.
    pub SculptBrushes("sculpt.brushes"): SculptBrushKind
}

engine_api::extension_point! {
    /// What changes the mask of a whole mesh.
    pub MaskChanges("sculpt.mask_changes"): MaskChange
}

/// What a change of the mask starts from. Those of the same group are shown together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MaskGroup {
    /// Nothing: all the vertices get the same value, or the opposite of theirs.
    Whole,
    /// The mask that is there.
    Mask,
    /// The shape of the mesh.
    Shape,
    /// Chance.
    Chance,
}

/// A change of the mask of a mesh, such as its opposite.
#[derive(Clone, Copy, Debug)]
pub struct MaskChange {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// The one with the smallest number comes first.
    pub order: i32,
    pub group: MaskGroup,
    /// While the mouse is over the view.
    pub shortcut: Option<KeyboardShortcut>,
    /// The new value of each vertex, from 0 to 1.
    pub change: fn(&MaskInput) -> Vec<f32>,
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
    /// See [`mask`](sculpt_types::SculptBrush::mask).
    pub mask: Option<MaskEffect>,
    pub reach: Reach,
    /// [`Ball`](Footprint::Ball) lets the user choose a circle instead.
    pub footprint: Footprint,
    /// See [`passes`](sculpt_types::SculptBrush::passes).
    pub passes: u32,
    /// See [`reads_start`](sculpt_types::SculptBrush::reads_start).
    pub reads_start: bool,
    /// Whether it goes where the colors of its texture say, see [`relief`](SculptSample::relief).
    pub reads_relief: bool,
    /// Whether the user chooses if it [`builds_up`](sculpt_types::SculptBrush::builds_up). The others always do.
    pub can_build_up: bool,
    /// Whether it only does something while it moves.
    pub needs_motion: bool,
    /// What it needs of the plane, for the user to only see the settings that count.
    pub plane_use: PlaneUse,
    /// The names of what it does and of the opposite, if it can do both.
    pub ways: Option<[&'static str; 2]>,
    /// What only this brush has. The effect finds their values in [`own`](Dab::own).
    pub own: &'static [OwnSetting],
    /// What the user finds first.
    pub defaults: SculptDefaults,
    /// Whether another brush becomes this one while Shift is held. Only one should among those that move the surface, and
    /// only one among those of the mask.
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

/// What a brush needs of the plane below it, see [`SculptPlane`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlaneUse {
    Nothing,
    /// Where it looks.
    Normal,
    /// Where it looks and how high it is.
    #[default]
    Plane,
}

/// A number that only one brush has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnSetting {
    pub label: &'static str,
    /// What the user finds first.
    pub start: f32,
    /// The smallest and the largest value.
    pub limits: [f32; 2],
    pub unit: OwnUnit,
}

/// What an [`OwnSetting`] measures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OwnUnit {
    /// A part of something.
    #[default]
    Share,
    /// In meters for the user, and in the space of the mesh for the effect.
    Length,
    /// In degrees for the user, and in radians for the effect.
    Angle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptDefaults {
    /// From 0 to 1.
    pub strength: f32,
    /// Between two times that the brush touches the surface, as a part of its width.
    pub spacing: f32,
    /// Id of how it gets weaker from its center. Empty for the first one.
    pub falloff: &'static str,
    /// See [`hardness`](sculpt_types::SculptBrush::hardness).
    pub hardness: f32,
    /// See [`smoothing`](sculpt_types::SculptBrush::smoothing).
    pub smoothing: f32,
    pub plane: SculptPlane,
    /// See [`builds_up`](sculpt_types::SculptBrush::builds_up).
    pub builds_up: bool,
    /// Whether it does the second of its [`ways`](SculptBrushKind::ways).
    pub is_inverted: bool,
}

impl SculptBrushKind {
    /// A brush that does nothing yet, for the others to only say what they have that is not usual.
    ///
    /// # Arguments
    ///
    /// * `family` - Those that it is shown with.
    pub const fn new(family: BrushFamily) -> Self {
        /// Leaves the surface as it is.
        const fn nothing(_: &SculptSample, _: &Dab) -> glam::Vec3 {
            glam::Vec3::ZERO
        }
        Self {
            id: "",
            label: "",
            help: "",
            icon: Icon::Brush,
            family,
            order: 0,
            effect: nothing,
            mask: None,
            reach: Reach::Below,
            footprint: Footprint::Ball,
            passes: 1,
            reads_start: false,
            reads_relief: false,
            can_build_up: false,
            needs_motion: false,
            plane_use: PlaneUse::Plane,
            ways: None,
            own: &[],
            defaults: SculptDefaults::USUAL,
            is_quick: false,
        }
    }
}

impl SculptDefaults {
    pub const USUAL: Self = Self {
        strength: 0.5,
        spacing: 0.1,
        falloff: "brushes.smooth",
        hardness: 0.0,
        smoothing: 0.0,
        plane: SculptPlane::USUAL,
        builds_up: false,
        is_inverted: false,
    };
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

/// Every change of the mask, the first one to show first.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn mask_changes(extensions: &Extensions) -> Vec<MaskChange> {
    let all = extensions.get::<MaskChanges>();
    let mut all: Vec<_> = all.filter_map(|change| change.call(|it| *it)).collect();
    all.sort_by_key(|change| (change.group, change.order, change.id));
    all
}
