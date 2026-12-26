use editor_api::FieldLook;

engine_api::extension_point! {
    /// How the modifiers are listed.
    pub ModifierLooks("modeling.modifier_looks"): ModifierLook
}

/// A modifier, in the menu that adds one. The [`ComponentLook`](editor_api::ComponentLook) of its
/// component has its name and its icon, and tells how its settings are shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModifierLook {
    /// Id of the component.
    pub component: &'static str,
    /// Those that do the same kind of things are together, with this title.
    pub group: &'static str,
}

impl ModifierLook {
    /// Makes a new mesh out of the one that is there.
    pub const GENERATE: &str = "Generate";
    /// Moves the vertices.
    pub const DEFORM: &str = "Deform";
    /// Changes what vertices, edges, faces and corners have, such as weights and texture coordinates.
    pub const DATA: &str = "Data";
}

/// How the kinds of `Fade` are shown, for the field `fade` of a modifier.
pub fn fade_field() -> FieldLook {
    FieldLook::new("fade", "Falloff").variants(&[
        ("Smooth", "Smooth curve"),
        ("Round", "Round curve"),
        ("Linear", "Linear"),
        ("Sharp", "Sharp curve"),
        ("Root", "Root curve"),
        ("InverseSquare", "Inverse square"),
        ("Constant", "Constant"),
    ])
}
