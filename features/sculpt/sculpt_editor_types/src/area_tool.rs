use editor_api::egui::Key;
use editor_api::ui_kit::Icon;
use engine_api::Extensions;
use sculpt_types::{AreaInput, SculptEdit};

engine_api::extension_point! {
    /// What the user can do to a part of the view that they draw.
    pub SculptAreaTools("sculpt.area_tools"): AreaTool
}

/// What a tool does to an area. If it cannot do anything, it is a sentence that says why, to translate.
pub type AreaChange = fn(&AreaInput) -> Result<SculptEdit, &'static str>;

/// How the user draws a part of the view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AreaShape {
    #[default]
    Box,
    Lasso,
    /// What is on one side of it.
    Line,
    /// From point to point.
    Polygon,
}

/// Something that the user does to a part of the view that they draw, such as protecting it.
#[derive(Clone, Copy, Debug)]
pub struct AreaTool {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// What it does, in a few words.
    pub help: &'static str,
    pub icon: Icon,
    /// The one with the smallest number comes first.
    pub order: i32,
    /// What the user can draw for it. There is at least one.
    pub shapes: &'static [AreaShape],
    /// Whether it can do the opposite, with Ctrl.
    pub has_opposite: bool,
    /// Takes it with its first shape, while the mouse is over the view. B is not used by the view; with another key, both
    /// answer.
    pub key: Option<Key>,
    /// Whether it uses the whole volume of the area, and not only the surface that is in it.
    pub is_volume: bool,
    /// What the user can choose for it, besides the area.
    pub options: &'static [AreaOption],
    pub change: AreaChange,
}

/// Something that the user chooses for a tool. The first choice is the one that they find first.
#[derive(Clone, Copy, Debug)]
pub struct AreaOption {
    pub label: &'static str,
    pub choices: &'static [&'static str],
    /// Whether it changes something, from the numbers of what is chosen for all the options of the tool.
    pub is_used: fn(&[usize]) -> bool,
}

impl AreaShape {
    pub const ALL: [Self; 4] = [Self::Box, Self::Lasso, Self::Line, Self::Polygon];
}

impl AreaTool {
    /// What the user draws with the tool: what they want if it can be, or else its first shape.
    ///
    /// # Arguments
    ///
    /// * `wanted` - What they want.
    ///
    /// # Panics
    ///
    /// Panics if the tool has no shape.
    pub fn shape(&self, wanted: AreaShape) -> AreaShape {
        match self.shapes.contains(&wanted) {
            true => wanted,
            false => self.shapes[0],
        }
    }
}

/// Every tool, the first one to show first.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn area_tools(extensions: &Extensions) -> Vec<AreaTool> {
    let all = extensions.get::<SculptAreaTools>();
    let mut all: Vec<_> = all.filter_map(|tool| tool.call(|it| *it)).collect();
    all.sort_by_key(|it| (it.order, it.id));
    all
}
