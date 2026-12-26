use editor_api::ui_kit::Icon;
use editor_api::{ComponentLook, FieldLook};

engine_api::extension_point! {
    /// How the user finds what they can look for in a mesh, and how its settings are shown.
    pub CheckLooks("modeling.check_looks"): CheckLook
}

/// How the workspace shows a [`MeshCheck`](modeling_types::MeshCheck).
#[derive(Clone, Debug)]
pub struct CheckLook {
    /// With the id of the check and the names of its settings.
    pub settings: ComponentLook,
    /// What the user reads, in English.
    pub label: &'static str,
    /// What is found, and what to think of it.
    pub help: &'static str,
    /// The one with the smallest number comes first.
    pub order: i32,
}

impl CheckLook {
    /// A check without any setting.
    ///
    /// # Arguments
    ///
    /// * `check` - The id of its settings.
    /// * `label` - What the user reads, in English.
    /// * `order` - Where it is in the list. The one with the smallest number comes first.
    pub fn new(check: &'static str, label: &'static str, order: i32) -> Self {
        Self {
            settings: ComponentLook::new(check, Icon::Warning).named(label),
            label,
            help: "",
            order,
        }
    }

    /// The id of the settings of the check.
    pub fn id(&self) -> &'static str {
        self.settings.id
    }

    /// Tells what is found.
    ///
    /// # Arguments
    ///
    /// * `text` - One or two sentences, in English.
    #[must_use]
    pub fn help(mut self, text: &'static str) -> Self {
        self.help = text;
        self
    }

    /// Adds a setting.
    ///
    /// # Arguments
    ///
    /// * `field` - How to show it.
    #[must_use]
    pub fn field(mut self, field: FieldLook) -> Self {
        self.settings = self.settings.field(field);
        self
    }
}
