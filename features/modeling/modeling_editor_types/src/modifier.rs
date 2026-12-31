use crate::Sample;
use editor_api::FieldLook;

engine_api::extension_point! {
    /// How the modifiers are listed.
    pub ModifierLooks("modeling.modifier_looks"): ModifierLook
}

/// A modifier, in the menu that adds one. The [`ComponentLook`](editor_api::ComponentLook) of its
/// component has its name and its icon, and tells how its settings are shown.
#[derive(Clone, Debug)]
pub struct ModifierLook {
    /// Id of the component.
    pub component: &'static str,
    /// Those that do the same kind of things are together, with this title.
    pub group: &'static str,
    /// Shows what it does.
    pub lesson: Option<ModifierLesson>,
}

/// A short example of what a modifier does. The real modifier is applied to a small mesh, again and again, while its
/// settings change.
#[derive(Clone, Copy, Debug)]
pub struct ModifierLesson {
    /// What the modifier does, in a few words, in English.
    pub purpose: &'static str,
    /// What there is at some point, from 0 at the start to 1 at the end.
    pub sample: fn(f32) -> Sample,
    /// Whether the end is the same as the start, for what never stops. The example does not wait then.
    pub is_loop: bool,
}

impl ModifierLesson {
    /// An example that goes from a start to an end.
    ///
    /// # Arguments
    ///
    /// * `purpose` - What the modifier does, in a few words, in English.
    /// * `sample` - What there is at some point, from 0 to 1.
    pub const fn new(purpose: &'static str, sample: fn(f32) -> Sample) -> Self {
        Self {
            purpose,
            sample,
            is_loop: false,
        }
    }

    /// The same for what never stops.
    #[must_use]
    pub const fn in_loop(self) -> Self {
        Self {
            is_loop: true,
            ..self
        }
    }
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
