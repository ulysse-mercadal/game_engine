engine_api::extension_point! {
    /// How the modifiers are listed.
    pub ModifierLooks("modeling.modifier_looks"): ModifierLook
}

/// A modifier, in the menu that adds one. Its settings are shown with the
/// [`ComponentLook`](editor_api::ComponentLook) of its component, which also has its icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModifierLook {
    /// Id of the component.
    pub component: &'static str,
    /// What the user reads.
    pub label: &'static str,
    /// Those that do the same kind of things are together, with this title.
    pub group: &'static str,
}

impl ModifierLook {
    /// Makes a new mesh out of the one that is there.
    pub const GENERATE: &str = "Generate";
    /// Moves the vertices.
    pub const DEFORM: &str = "Deform";
}
