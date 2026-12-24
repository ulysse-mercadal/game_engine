use editor_api::{EditorPlugin, EditorRegistrar, Panel, PanelContext, Place, View};
use engine::{Engine, PluginError, PluginState};
use engine_api::Manifest;
use engine_api::ecs::{catch_panic, drop_safely};
use plugin_host::Target;

/// Panels of every plugin of the editor.
#[derive(Default)]
pub struct Panels {
    plugins: Vec<Installed>,
}

struct Installed {
    manifest: Manifest,
    panels: Vec<PanelSlot>,
    plugin: Box<dyn EditorPlugin>,
}

pub struct PanelSlot {
    pub id: &'static str,
    pub title: String,
    pub place: Place,
    pub view: View,
    panel: Box<dyn Panel>,
    /// Why it was stopped.
    failure: Option<String>,
}

impl PanelSlot {
    /// Draws the panel, or tells why it is stopped. Returns the reason the first time.
    pub fn ui(
        &mut self,
        ui: &mut editor_api::egui::Ui,
        context: &mut PanelContext,
    ) -> Option<String> {
        if let Some(failure) = &self.failure {
            ui.label(format!("This panel stopped: {failure}"));
            return None;
        }
        let failure = catch_panic(|| self.panel.ui(ui, context)).err()?;
        self.failure = Some(failure.clone());
        Some(format!("the panel `{}` stopped: {failure}", self.title))
    }
}

impl Panels {
    pub fn iter(&self) -> impl Iterator<Item = &PanelSlot> {
        self.plugins.iter().flat_map(|plugin| &plugin.panels)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut PanelSlot> {
        self.plugins
            .iter_mut()
            .flat_map(|plugin| &mut plugin.panels)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut PanelSlot> {
        self.iter_mut().find(|panel| panel.id == id)
    }

    /// Dependencies of the plugin of a panel that do not run.
    pub fn missing(&self, panel: &str, engine: &Engine) -> Vec<&'static str> {
        let owns = |plugin: &&Installed| plugin.panels.iter().any(|it| it.id == panel);
        let plugin = self.plugins.iter().find(owns);
        let dependencies = plugin.map_or(&[][..], |it| &it.manifest.dependencies);
        let dependencies = dependencies.iter().copied();
        dependencies
            .filter(|id| engine.plugin_state(id) != Some(&PluginState::Active))
            .collect()
    }

    /// Lets the panels that failed try again, once something was reloaded.
    pub fn restart(&mut self) {
        self.iter_mut().for_each(|panel| panel.failure = None);
    }

    fn check(&self, removed: &[&str], added: &[Installed]) -> Result<(), PluginError> {
        for (index, plugin) in added.iter().enumerate() {
            let id = plugin.manifest.id;
            if added[..index].iter().any(|other| other.manifest.id == id) {
                return Err(PluginError::DuplicateId(id));
            }
        }
        let is_replaced = |plugin: &&Installed| {
            let id = plugin.manifest.id;
            removed.contains(&id) || added.iter().any(|new| new.manifest.id == id)
        };
        let kept = self.plugins.iter().filter(|plugin| !is_replaced(plugin));
        let mut owners: Vec<(&str, &'static str)> = Vec::new();
        for plugin in kept.chain(added) {
            for panel in &plugin.panels {
                if let Some((_, owner)) = owners.iter().find(|(id, _)| *id == panel.id) {
                    let resource = panel.id;
                    return Err(PluginError::ResourceConflict { resource, owner });
                }
                owners.push((panel.id, plugin.manifest.id));
            }
        }
        Ok(())
    }
}

impl Installed {
    fn new(plugin: Box<dyn EditorPlugin>) -> Result<Self, PluginError> {
        let created = catch_panic(|| {
            let mut registrar = EditorRegistrar::default();
            plugin.register(&mut registrar);
            let panels = registrar.into_panels().into_iter();
            let panels = panels.map(|registered| PanelSlot {
                id: registered.id,
                title: registered.panel.title().to_owned(),
                place: registered.place,
                view: View::default(),
                panel: registered.panel,
                failure: None,
            });
            (plugin.manifest(), panels.collect())
        });
        let (manifest, panels) = created.map_err(|message| PluginError::Panic {
            plugin: "unknown",
            message,
        })?;
        Ok(Self {
            manifest,
            panels,
            plugin,
        })
    }

    /// Stops the plugin, whose destructors may panic.
    fn remove(self) {
        self.panels.into_iter().for_each(drop_safely);
        drop_safely(self.plugin);
    }
}

impl Target for Panels {
    type Plugin = dyn EditorPlugin;
    const BUILD_ID: u64 = editor_api::BUILD_ID;

    fn symbol(crate_name: &str) -> String {
        editor_api::symbol(crate_name)
    }

    fn manifest(plugin: &Self::Plugin) -> Manifest {
        plugin.manifest()
    }

    fn replace(
        &mut self,
        removed: &[&str],
        added: Vec<Box<Self::Plugin>>,
    ) -> Result<(), PluginError> {
        let (added, failed): (Vec<_>, Vec<_>) = added
            .into_iter()
            .map(Installed::new)
            .partition(Result::is_ok);
        let added: Vec<_> = added.into_iter().flatten().collect();
        let failure = failed.into_iter().find_map(Result::err);
        let checked = failure.map_or_else(|| self.check(removed, &added), Err);
        if let Err(error) = checked {
            added.into_iter().for_each(Installed::remove);
            return Err(error);
        }
        let ids = added.iter().map(|plugin| plugin.manifest.id);
        for id in removed.iter().copied().chain(ids) {
            self.uninstall(id);
        }
        self.plugins.extend(added);
        Ok(())
    }

    fn uninstall(&mut self, id: &str) -> bool {
        let position = self.plugins.iter().position(|it| it.manifest.id == id);
        let removed = position.map(|index| self.plugins.remove(index));
        removed.map(Installed::remove).is_some()
    }

    fn is_installed(&self, id: &str) -> bool {
        self.plugins.iter().any(|it| it.manifest.id == id)
    }
}
