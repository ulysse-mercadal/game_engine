use editor_api::egui::{Context, Id, Theme};
use editor_api::ui_kit::{self, Language, Typeface};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Asked once, because it does not change while the editor runs.
fn system_language() -> Language {
    static LANGUAGE: LazyLock<Language> = LazyLock::new(|| {
        let locale = sys_locale::get_locale().unwrap_or_default();
        Language::of_locale(&locale)
    });
    *LANGUAGE
}

/// What the user chose for every project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub is_dark: bool,
    pub typeface: Typeface,
    /// `None` for the one of the system.
    pub language: Option<Language>,
    /// Whether an AI may connect to the editor. The user decides in the preferences.
    pub allows_ai: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            is_dark: true,
            typeface: Typeface::default(),
            language: None,
            allows_ai: false,
        }
    }
}

impl Preferences {
    /// The language that the user chose, or the one of the system.
    pub fn language(self) -> Language {
        self.language.unwrap_or_else(system_language)
    }

    /// Makes the window follow the preferences. Returns false if it already does.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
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
        ui_kit::set_language(self.language());
        self.typeface.install(ctx);
        true
    }
}
