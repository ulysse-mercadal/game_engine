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
    /// `directory` is where the build puts the libraries. Problems go in the messages of
    /// the editor, which works without the plugins that have one.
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

    /// Call it between two frames.
    pub fn reload_changed(&mut self, editor: &mut Editor) {
        let logic = self.logic.reload_changed(&mut editor.engine);
        let panels = self.panels.reload_changed(&mut editor.panels);
        if !logic.reloaded.is_empty() {
            editor.panels.restart();
            // They run the old version, that the panels cannot read anymore.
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

fn report(editor: &mut Editor, result: Result<(), HostError>) {
    if let Err(error) = result {
        let text = error.to_string();
        editor.messages.add(Level::Error, "extension", text);
    }
}
