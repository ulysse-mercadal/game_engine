use editor_api::ui_kit::{keypad_text, tr};
use engine_api::ecs::Resource;

/// Where the view looks from, along an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
    Right,
    Left,
    Top,
    Bottom,
}

impl Side {
    pub const ALL: [Self; 6] = [
        Self::Front,
        Self::Back,
        Self::Right,
        Self::Left,
        Self::Top,
        Self::Bottom,
    ];

    /// What the user reads.
    pub fn label(self) -> &'static str {
        match self {
            Self::Front => tr("From the front"),
            Self::Back => tr("From the back"),
            Self::Right => tr("From the right"),
            Self::Left => tr("From the left"),
            Self::Top => tr("From the top"),
            Self::Bottom => tr("From the bottom"),
        }
    }

    /// What the user reads for its key.
    pub fn keys(self) -> String {
        let (key, has_command) = match self {
            Self::Front => ("1", false),
            Self::Back => ("1", true),
            Self::Right => ("3", false),
            Self::Left => ("3", true),
            Self::Top => ("7", false),
            Self::Bottom => ("7", true),
        };
        keypad_text(key, has_command)
    }
}

/// What the view of the scene does at the next frame, for a menu or a key of a plugin. It is in the session until then.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
#[resource(id = "scene.asked_view")]
pub enum AskedView {
    /// Shows the selected objects whole.
    Selection,
    /// Shows every object whole.
    Everything,
    /// Only shows the selected objects and what is below them, or everything again.
    Isolated,
    From(Side),
}
