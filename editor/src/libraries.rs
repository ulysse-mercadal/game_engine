use crate::panels::Panels;
use crate::{Editor, Project};
use editor_api::Level;
use editor_api::ui_kit::tr_with;
use engine::Engine;
use plugin_host::{HostError, PluginHost, Reload};
use std::io;
use std::path::Path;

/// Loads the plugins of a project from the libraries that the build makes, and loads
/// them again when they change.
pub struct Libraries {
    logic: PluginHost<Engine>,
    panels: PluginHost<Panels>,
}

impl Libraries {
    /// Loads the plugins of a project. Problems go in the messages of the editor, which
    /// works without the plugins that have one.
    ///
    /// # Arguments
    ///
    /// * `directory` - Where the build puts the libraries.
    /// * `project` - The project.
    /// * `editor` - What gets the plugins.
    ///
    /// # Errors
    ///
    /// Fails if there is no place for the copies of the libraries.
    pub fn load(directory: &Path, project: &Project, editor: &mut Editor) -> io::Result<Self> {
        let mut logic = PluginHost::new(directory)?;
        let mut panels = PluginHost::new(directory)?;
        for name in project.settings.logic() {
            let loaded = logic.load(&mut editor.engine, name);
            report(editor, loaded);
        }
        for name in &project.settings.editor_plugins {
            let loaded = panels.load(&mut editor.panels, name);
            report(editor, loaded);
        }
        editor.report_stopped_plugins();
        Ok(Self { logic, panels })
    }

    /// Loads again the libraries that were built since the last time. To call between
    /// two frames. The games of the players stop when the logic changes, since they run
    /// its old version, that the panels cannot read anymore.
    ///
    /// # Arguments
    ///
    /// * `editor` - The editor.
    pub fn reload_changed(&mut self, editor: &mut Editor) {
        let logic = self.logic.reload_changed(&mut editor.engine);
        let panels = self.panels.reload_changed(&mut editor.panels);
        if !logic.reloaded.is_empty() {
            editor.panels.restart();
            editor.stop_party();
        }
        for Reload { reloaded, errors } in [logic, panels] {
            for name in reloaded {
                let text = tr_with("{name} was reloaded", &[("name", &name)]);
                editor.messages.add(Level::Information, "extension", text);
            }
            for error in errors {
                report(editor, Err(error));
            }
        }
        editor.report_stopped_plugins();
    }
}

/// Tells the user why a library was not loaded.
///
/// # Arguments
///
/// * `editor` - The editor.
/// * `result` - How it went.
fn report(editor: &mut Editor, result: Result<(), HostError>) {
    if let Err(error) = result {
        let text = error.to_string();
        editor.messages.add(Level::Error, "extension", text);
    }
}
