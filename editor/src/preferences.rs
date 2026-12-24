use editor_api::egui::{Context, Id, Theme};
use editor_api::ui_kit::{self, Typeface};
use serde::{Deserialize, Serialize};

/// What the user chose for every project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub is_dark: bool,
    pub typeface: Typeface,
    /// See [`crate::assistant`].
    pub allows_ai: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            is_dark: true,
            typeface: Typeface::default(),
            allows_ai: false,
        }
    }
}

impl Preferences {
    /// Returns false if the window already follows them.
    pub fn apply(self, ctx: &Context) -> bool {
        let id = Id::unique("preferences");
        if ctx.data(|data| data.get_temp(id)) == Some(self) {
            return false;
        }
        ctx.data_mut(|data| data.insert_temp(id, self));
        ui_kit::install(ctx);
        ctx.set_theme(if self.is_dark {
            Theme::Dark
        } else {
            Theme::Light
        });
        self.typeface.install(ctx);
        true
    }
}
