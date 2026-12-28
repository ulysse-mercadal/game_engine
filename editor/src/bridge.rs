//! How an AI starts the program that connects it to the editor.

use ai_link::is_in_flatpak;
use std::env::consts::EXE_SUFFIX;
use std::env::{current_exe, var, var_os};
use std::path::Path;

/// Name of the program, which is beside this one.
const NAME: &str = "engine-mcp";

/// The command that an AI runs.
#[derive(Debug, PartialEq, Eq)]
pub struct Bridge {
    pub program: String,
    pub arguments: Vec<String>,
}

impl Bridge {
    /// Finds the command. What an AppImage or a Flatpak contains cannot be started from
    /// outside, so the package itself is asked to start it.
    pub fn find() -> Self {
        let this = current_exe().unwrap_or_default();
        let package = match is_in_flatpak() {
            true => var("FLATPAK_ID").ok().map(Self::in_flatpak),
            false => Self::in_app_image(&this),
        };
        package.unwrap_or_else(|| Self {
            program: this
                .with_file_name(format!("{NAME}{EXE_SUFFIX}"))
                .display()
                .to_string(),
            arguments: Vec::new(),
        })
    }

    /// The command for a Flatpak.
    ///
    /// # Arguments
    ///
    /// * `id` - The name that Flatpak gives to the engine.
    fn in_flatpak(id: String) -> Self {
        Self {
            program: "flatpak".into(),
            arguments: vec!["run".into(), format!("--command={NAME}"), id],
        }
    }

    /// The command for an AppImage. Returns `None` if the editor does not come from one. A
    /// terminal that does gives the same variables to all that it starts.
    ///
    /// # Arguments
    ///
    /// * `this` - The program that runs.
    fn in_app_image(this: &Path) -> Option<Self> {
        let content = var_os("APPDIR")?;
        this.starts_with(content).then_some(Self {
            program: var("APPIMAGE").ok()?,
            arguments: vec![NAME.into()],
        })
    }
}
