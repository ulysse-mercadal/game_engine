//! What plugins can add to the tools that sculpt.

mod area_tool;
mod command;
mod filter;
mod goal;
mod guard;
mod pivot;
mod remake;
mod section;
mod spread;

use editor_api::ui_kit::Icon;
use engine_api::Extensions;
use sculpt_types::{
    Cloth, Dab, Footprint, GripEffect, Mark, Reach, SculptEffect, SculptPlane, SculptSample,
};

pub use area_tool::{AreaChange, AreaOption, AreaShape, AreaTool, SculptAreaTools, area_tools};
pub use command::{
    CommandChange, CommandKind, CommandMenu, SculptCommand, SculptCommands, sculpt_commands,
};
pub use filter::{FilterGoals, SculptFilterKind, SculptFilters, sculpt_filters};
pub use goal::{GoalMaker, GoalScene};
pub use guard::{GuardFamily, GuardValue, SculptGuardKind, SculptGuards, sculpt_guards};
pub use pivot::{SculptPivotKind, SculptPivots, sculpt_pivots};
pub use remake::{SculptRemake, SculptRemakes, sculpt_remakes};
pub use section::{SculptSection, SculptSections, SectionKey, section_keys};
pub use spread::{SculptSpread, SculptSpreads, sculpt_spreads};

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
    /// See [`mark`](sculpt_types::SculptBrush::mark).
    pub mark: Option<Mark>,
    pub reach: Reach,
    /// [`Ball`](Footprint::Ball) lets the user choose a circle instead.
    pub footprint: Footprint,
    /// See [`grip`](sculpt_types::SculptBrush::grip).
    pub grip: Option<GripEffect>,
    /// See [`cloth`](sculpt_types::SculptBrush::cloth). The user can change what the cloth is made of.
    pub cloth: Option<Cloth>,
    /// Finds where the vertices [should be](SculptSample::goal) before each stroke, for an effect that brings them there.
    pub goal: Option<GoalMaker>,
    /// See [`passes`](sculpt_types::SculptBrush::passes).
    pub passes: u32,
    /// See [`reads_start`](sculpt_types::SculptBrush::reads_start).
    pub reads_start: bool,
    /// See [`reads_groups`](sculpt_types::SculptBrush::reads_groups).
    pub reads_groups: bool,
    /// See [`slides`](sculpt_types::SculptBrush::slides).
    pub slides: bool,
    /// Whether it goes where the colors of its texture say, see [`relief`](SculptSample::relief).
    pub reads_relief: bool,
    /// Whether the user chooses if it [`builds_up`](sculpt_types::SculptBrush::builds_up). The others always do.
    pub can_build_up: bool,
    /// Whether it only does something while it moves.
    pub needs_motion: bool,
    /// Whether the faces below it get another size.
    pub detail: DetailUse,
    /// What it needs of the plane, for the user to only see the settings that count.
    pub plane_use: PlaneUse,
    /// Whether it lays the [color](sculpt_types::Paint) that the user chose. It lays the second one in place of doing the
    /// opposite.
    pub uses_color: bool,
    /// The names of what it does and of the opposite, if it can do both.
    pub ways: Option<[&'static str; 2]>,
    /// What only this brush has. The effect finds their values in [`own`](Dab::own).
    pub own: &'static [OwnSetting],
    /// What the user finds first.
    pub defaults: SculptDefaults,
    /// Id of the brush that it becomes while Shift is held. The user keeps the size of this one.
    pub with_shift: &'static str,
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

/// Whether the faces below a brush get another size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DetailUse {
    /// Never, as it would undo what the user made with the others.
    Never,
    /// If the user wants it.
    #[default]
    Chosen,
    /// Always, and it does nothing else.
    Only,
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
    /// Nothing: it is the number of one of these names, from 0.
    Choice(&'static [&'static str]),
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
    /// Whether it goes on while the button is down and the mouse stays in place.
    pub goes_on: bool,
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
            mark: None,
            reach: Reach::Below,
            footprint: Footprint::Ball,
            grip: None,
            cloth: None,
            goal: None,
            passes: 1,
            reads_start: false,
            reads_groups: false,
            slides: false,
            reads_relief: false,
            can_build_up: false,
            needs_motion: false,
            detail: DetailUse::Chosen,
            plane_use: PlaneUse::Plane,
            uses_color: false,
            ways: None,
            own: &[],
            defaults: SculptDefaults::USUAL,
            with_shift: "sculpt.smooth",
        }
    }
}

impl SculptBrushKind {
    /// Whether the faces below it can get another size during a stroke. Not for one that needs to know the surface of the
    /// start, or something that each face has.
    pub fn can_refine(&self) -> bool {
        let needs_same_faces = self.mark.is_some()
            || self.cloth.is_some()
            || self.reads_start
            || self.reads_groups
            || self.reach == Reach::Start;
        self.detail != DetailUse::Never && !needs_same_faces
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
        goes_on: false,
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
