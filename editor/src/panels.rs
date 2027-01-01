use crate::messages::EditorPanels;
use editor_api::egui::{Context, KeyboardShortcut, Order, Rect, Ui};
use editor_api::ui_kit::{Icon, add_texts};
use editor_api::{
    ActionLine, ComponentLook, EditorPlugin, EditorRegistration, Looks, Panel, PanelContext, Place,
    PlacedPanel, RegisteredAction, SavedFiles, SavesFiles, View, Workspace,
};
use engine::{Engine, PluginError, PluginState};
use engine_api::ecs::{Definition, catch_panic, drop_safely};
use engine_api::{Extensions, Manifest, SharedExtension};
use plugin_host::Target;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Panels of every plugin of the editor.
#[derive(Default)]
pub struct Panels {
    plugins: Vec<Installed>,
    /// Those of the plugins, with the panels that they get.
    workspaces: Vec<Arc<Workspace>>,
    looks: Looks,
    /// Those that failed, by id.
    stopped_actions: BTreeSet<&'static str>,
    /// Those of the plugins whose dependencies run.
    extensions: Extensions,
}

struct Installed {
    manifest: Manifest,
    panels: Vec<PanelSlot>,
    workspaces: Vec<Workspace>,
    looks: Vec<ComponentLook>,
    actions: Vec<Arc<dyn RegisteredAction>>,
    definitions: Vec<Definition>,
    extensions: ExtensionState,
    /// What saves its files, even once its extensions are gone.
    savers: Vec<Arc<SharedExtension<dyn SavesFiles>>>,
    plugin: Box<dyn EditorPlugin>,
}

/// The ids of what the plugins add, such as their panels, each with its plugin.
#[derive(Default)]
struct Owners(Vec<(&'static str, &'static str)>);

impl Owners {
    /// Notes who adds an item.
    ///
    /// # Arguments
    ///
    /// * `resource` - The id of the item.
    /// * `plugin` - The id of the plugin that adds it.
    ///
    /// # Errors
    ///
    /// Fails if a plugin already adds an item with this id.
    fn add(&mut self, resource: &'static str, plugin: &'static str) -> Result<(), PluginError> {
        if let Some((_, owner)) = self.0.iter().find(|(id, _)| *id == resource) {
            return Err(PluginError::ResourceConflict { resource, owner });
        }
        self.0.push((resource, plugin));
        Ok(())
    }
}

/// What saves the files of a plugin.
pub struct Saver {
    /// The id of the plugin.
    pub plugin: &'static str,
    /// Whether the plugin no longer runs. What fails must then not prevent the user from saving
    /// the rest, since nothing can be done about it.
    pub is_stopped: bool,
    pub item: Arc<SharedExtension<dyn SavesFiles>>,
}

/// An action, to use it now.
pub struct ReadyAction {
    pub id: &'static str,
    pub action: Arc<dyn RegisteredAction>,
    /// Whether the plugins that it needs run.
    pub is_ready: bool,
}

impl ReadyAction {
    /// The lines of the menu, with their numbers.
    pub fn lines(&self) -> impl Iterator<Item = (&Self, usize, &ActionLine)> {
        let lines = self.action.lines().into_iter().enumerate();
        lines.map(move |(index, line)| (self, index, line))
    }
}

/// What became of the items that a plugin plugs in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExtensionState {
    Absent,
    Present,
    /// One of them panicked. They are gone until something is reloaded.
    Failed,
}

pub struct PanelSlot {
    pub id: &'static str,
    pub title: String,
    pub icon: Icon,
    pub is_full: bool,
    pub can_be_narrow: bool,
    pub takes_files: bool,
    /// `None` if it is only in the workspaces that name it.
    pub place: Option<Place>,
    pub view: View,
    /// Where it was drawn in the last frame, if it was.
    area: Option<Rect>,
    panel: Box<dyn Panel>,
    /// Why it was stopped.
    failure: Option<String>,
}

impl PanelSlot {
    /// Draws the panel. Returns why it stopped, if it just did: it must not be drawn
    /// again until it is restarted.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `context` - What it can use.
    pub fn ui(&mut self, ui: &mut Ui, context: &mut PanelContext) -> Option<String> {
        self.area = Some(ui.clip_rect());
        self.failure = catch_panic(|| self.panel.ui(ui, context)).err();
        self.failure.clone()
    }

    /// See [`Panel::follow`]. Returns why the panel stopped, if it just did.
    ///
    /// # Arguments
    ///
    /// * `window` - The window.
    /// * `context` - What it can use.
    pub fn follow(&mut self, window: &Context, context: &mut PanelContext) -> Option<String> {
        self.failure = catch_panic(|| self.panel.follow(window, context)).err();
        self.failure.clone()
    }

    /// Whether it was drawn in this frame.
    pub fn is_drawn(&self) -> bool {
        self.area.is_some()
    }

    /// See [`Panel::shortcuts`].
    fn shortcuts(&self) -> Vec<KeyboardShortcut> {
        match self.failure {
            None => catch_panic(|| self.panel.shortcuts()).unwrap_or_default(),
            Some(_) => Vec::new(),
        }
    }

    /// Only while it is drawn.
    fn is_busy(&self) -> bool {
        let is_working = self.failure.is_none() && self.area.is_some();
        is_working && catch_panic(|| self.panel.is_busy()).unwrap_or(false)
    }

    /// Why the panel stopped, if it did.
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    /// Lets the panel try again.
    pub fn restart(&mut self) {
        self.failure = None;
    }
}

impl Panels {
    /// Every panel.
    pub fn iter(&self) -> impl Iterator<Item = &PanelSlot> {
        self.plugins.iter().flat_map(|plugin| &plugin.panels)
    }

    /// Every panel, to change them.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut PanelSlot> {
        self.plugins
            .iter_mut()
            .flat_map(|plugin| &mut plugin.panels)
    }

    /// A panel, to change it.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of the panel.
    pub fn get_mut(&mut self, id: &str) -> Option<&mut PanelSlot> {
        self.iter_mut().find(|panel| panel.id == id)
    }

    /// A panel to change, with what every panel can read.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of the panel.
    pub fn get_with_shared(&mut self, id: &str) -> Option<(&mut PanelSlot, &Looks, &Extensions)> {
        let mut panels = self
            .plugins
            .iter_mut()
            .flat_map(|plugin| &mut plugin.panels);
        let panel = panels.find(|panel| panel.id == id)?;
        Some((panel, &self.looks, &self.extensions))
    }

    /// In the order of their tabs. There is always one.
    pub fn workspaces(&self) -> &[Arc<Workspace>] {
        &self.workspaces
    }

    /// Where a panel goes in a workspace, even if it is made for others.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    /// * `workspace` - The workspace.
    pub fn placed(&self, panel: &str, workspace: &Workspace) -> Option<PlacedPanel> {
        let mut panels = self.placed_in(workspace).into_iter();
        panels.find(|it| it.id == panel)
    }

    /// Where every panel goes in a workspace, those that it names first.
    ///
    /// # Arguments
    ///
    /// * `workspace` - The workspace.
    pub fn placed_in(&self, workspace: &Workspace) -> Vec<PlacedPanel> {
        let mut panels = workspace.panels.clone();
        for panel in self.iter() {
            let place = panel.place.unwrap_or(Place::Right);
            add_panel(&mut panels, panel.id, place);
        }
        panels
    }

    /// To call before the panels are drawn.
    pub fn forget_areas(&mut self) {
        self.iter_mut().for_each(|panel| panel.area = None);
    }

    /// See [`Panel::is_busy`].
    pub fn are_busy(&self) -> bool {
        self.iter().any(PanelSlot::is_busy)
    }

    /// The keys that are for the panel under the mouse. A menu or a dialog can be over it.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub fn shortcuts(&self, ctx: &Context) -> Vec<KeyboardShortcut> {
        let mouse = ctx.pointer_latest_pos().filter(|mouse| {
            let layer = ctx.layer_id_at(*mouse);
            layer.is_none_or(|layer| layer.order == Order::Background)
        });
        let Some(mouse) = mouse else {
            return Vec::new();
        };
        let is_under = |panel: &&PanelSlot| panel.area.is_some_and(|it| it.contains(mouse));
        let panel = self.iter().find(is_under);
        panel.map_or_else(Vec::new, PanelSlot::shortcuts)
    }

    /// What the plugins give to the others.
    pub fn extensions(&self) -> &Extensions {
        &self.extensions
    }

    /// What saves the files of the plugins, sorted by plugin. A plugin that stopped may have
    /// changes that the user did not save yet, so its files are still saved.
    pub fn savers(&self) -> Vec<Saver> {
        let mut plugins: Vec<_> = self.plugins.iter().collect();
        plugins.sort_by_key(|plugin| plugin.manifest.id);
        let savers = plugins.into_iter().flat_map(|plugin| {
            plugin.savers.iter().map(|item| Saver {
                plugin: plugin.manifest.id,
                is_stopped: plugin.extensions != ExtensionState::Present,
                item: item.clone(),
            })
        });
        savers.collect()
    }

    /// Adds and removes extensions, as the plugins of the engine start and stop. Returns
    /// why some of them stopped, by plugin.
    ///
    /// # Arguments
    ///
    /// * `engine` - The engine.
    pub fn update_extensions(&mut self, engine: &Engine) -> Vec<(&'static str, String)> {
        let mut failures = Vec::new();
        for failure in self.extensions.take_failures() {
            let mut plugins = self.plugins.iter_mut();
            let plugin = plugins.find(|it| it.manifest.id == failure.plugin);
            if let Some(plugin) = plugin.filter(|it| it.extensions == ExtensionState::Present) {
                plugin.extensions = ExtensionState::Failed;
                self.extensions.remove_plugin(failure.plugin);
                failures.push((failure.plugin, failure.message));
            }
        }
        for plugin in &mut self.plugins {
            let id = plugin.manifest.id;
            match (plugin.extensions, plugin.missing(engine).is_empty()) {
                (ExtensionState::Absent, true) => {
                    let result = plugin.plug_in(&mut self.extensions);
                    failures.extend(result.err().map(|error| (id, error)));
                }
                (ExtensionState::Present, false) => {
                    self.extensions.remove_plugin(id);
                    plugin.extensions = ExtensionState::Absent;
                }
                _ => {}
            }
        }
        failures
    }

    /// Everything that the plugins let the user and AIs do.
    ///
    /// # Arguments
    ///
    /// * `engine` - Tells which plugins run.
    pub fn actions(&self, engine: &Engine) -> Vec<ReadyAction> {
        let actions = self.plugins.iter().flat_map(|plugin| {
            let is_ready = plugin.missing(engine).is_empty();
            plugin.actions.iter().map(move |action| (action, is_ready))
        });
        let actions = actions.map(|(action, is_ready)| {
            let id = action.look().id;
            ReadyAction {
                id,
                action: action.clone(),
                is_ready: is_ready && !self.stopped_actions.contains(id),
            }
        });
        actions.collect()
    }

    /// How the components of the plugins are shown.
    pub fn looks(&self) -> &Looks {
        &self.looks
    }

    /// Refuses an action until a plugin is reloaded.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of the action.
    pub fn stop_action(&mut self, id: &'static str) {
        self.stopped_actions.insert(id);
    }

    /// The plugins of the panels, except the editor itself.
    pub fn manifests(&self) -> impl Iterator<Item = &Manifest> {
        let plugins = self.plugins.iter().map(|plugin| &plugin.manifest);
        plugins.filter(|manifest| manifest.id != EditorPanels::PLUGIN)
    }

    /// Everything that comes from the plugins, in their order.
    ///
    /// The panels of the editor come after the others.
    fn collect(&mut self) {
        self.plugins
            .sort_by_key(|plugin| plugin.manifest.id == EditorPanels::PLUGIN);
        self.workspaces = self.collect_workspaces();
        self.looks = Looks::default();
        self.stopped_actions.clear();
        for plugin in &self.plugins {
            self.looks.extend(&plugin.looks);
        }
    }

    /// If nothing gives a workspace for the usual panels, which the messages explain,
    /// there is one for them anyway.
    fn collect_workspaces(&self) -> Vec<Arc<Workspace>> {
        let known = self.plugins.iter().flat_map(|plugin| &plugin.workspaces);
        let mut known: Vec<_> = known.cloned().collect();
        if !known.iter().any(|workspace| workspace.has_common_panels) {
            let id = EditorPanels::PLUGIN;
            known.push(Workspace::new(id, "Panels", Icon::Plugin).with_common_panels());
        }
        known.sort_by_key(|workspace| (workspace.group, workspace.order, workspace.id));
        for workspace in known.iter_mut().filter(|it| it.has_common_panels) {
            for panel in self.iter() {
                if let Some(place) = panel.place {
                    add_panel(&mut workspace.panels, panel.id, place);
                }
            }
        }
        known.into_iter().map(Arc::new).collect()
    }

    /// The dependencies of the plugin of a panel that do not run.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    /// * `engine` - The engine.
    pub fn missing(&self, panel: &str, engine: &Engine) -> Vec<&'static str> {
        let owns = |plugin: &&Installed| plugin.panels.iter().any(|it| it.id == panel);
        let plugin = self.plugins.iter().find(owns);
        plugin.map_or_else(Vec::new, |plugin| plugin.missing(engine))
    }

    /// Lets what failed try again, once something was reloaded.
    pub fn restart(&mut self) {
        self.iter_mut().for_each(PanelSlot::restart);
        for plugin in &mut self.plugins {
            if plugin.extensions == ExtensionState::Failed {
                plugin.extensions = ExtensionState::Absent;
            }
        }
    }

    /// Checks that some plugins can be there with the others.
    ///
    /// # Arguments
    ///
    /// * `removed` - The ids of the plugins that leave.
    /// * `added` - The new ones.
    ///
    /// # Errors
    ///
    /// Fails if two of the new plugins have the same id, if two plugins add a panel, an
    /// action or a workspace with the same id, or if they use different versions of the
    /// same type.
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
        let mut definitions: Vec<(Definition, &'static str)> = Vec::new();
        let mut panels = Owners::default();
        let mut actions = Owners::default();
        let mut workspaces = Owners::default();
        for plugin in kept.chain(added) {
            let id = plugin.manifest.id;
            for new in &plugin.definitions {
                let mut known = definitions.iter();
                if let Some((_, other)) = known.find(|(it, _)| it.is_other_version_of(new)) {
                    return Err(PluginError::Mismatch {
                        definition: new.name,
                        plugins: [other, id],
                    });
                }
                definitions.push((*new, id));
            }
            for panel in &plugin.panels {
                panels.add(panel.id, id)?;
            }
            for action in &plugin.actions {
                actions.add(action.look().id, id)?;
            }
            for workspace in &plugin.workspaces {
                workspaces.add(workspace.id, id)?;
            }
        }
        Ok(())
    }
}

/// Adds a panel, unless it is already there.
///
/// # Arguments
///
/// * `panels` - The panels.
/// * `id` - The id of the new one.
/// * `place` - Where it goes.
fn add_panel(panels: &mut Vec<PlacedPanel>, id: &'static str, place: Place) {
    if panels.iter().all(|panel| panel.id != id) {
        let size = None;
        panels.push(PlacedPanel { id, place, size });
    }
}

impl Installed {
    /// The dependencies of the plugin that do not run.
    ///
    /// # Arguments
    ///
    /// * `engine` - The engine.
    fn missing(&self, engine: &Engine) -> Vec<&'static str> {
        let dependencies = self.manifest.dependencies.iter().copied();
        dependencies
            .filter(|id| engine.plugin_state(id) != Some(&PluginState::Active))
            .collect()
    }

    /// Asks a plugin for everything that it adds.
    ///
    /// # Arguments
    ///
    /// * `plugin` - The plugin.
    fn new(plugin: Box<dyn EditorPlugin>) -> Result<Self, PluginError> {
        let created = catch_panic(|| {
            let registration = EditorRegistration::of(&*plugin);
            for (language, file) in registration.texts {
                add_texts(language, file);
            }
            let panels = registration.panels.into_iter();
            let panels = panels.map(|registered| PanelSlot {
                id: registered.id,
                title: registered.panel.title().to_owned(),
                icon: registered.panel.icon(),
                is_full: registered.panel.is_full(),
                can_be_narrow: registered.panel.can_be_narrow(),
                takes_files: registered.panel.takes_files(),
                place: registered.place,
                view: View::default(),
                area: None,
                panel: registered.panel,
                failure: None,
            });
            (
                plugin.manifest(),
                panels.collect(),
                registration.workspaces,
                registration.looks,
                registration.actions,
                registration.definitions,
            )
        });
        let (manifest, panels, workspaces, looks, actions, definitions) =
            created.map_err(|message| PluginError::Panic {
                plugin: "unknown",
                message,
            })?;
        Ok(Self {
            manifest,
            panels,
            workspaces,
            looks,
            actions,
            definitions,
            extensions: ExtensionState::Absent,
            savers: Vec::new(),
            plugin,
        })
    }

    /// Adds what the plugin gives to the others. What it gave the last time must be
    /// gone.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What gets it.
    fn plug_in(&mut self, extensions: &mut Extensions) -> Result<(), String> {
        let id = self.manifest.id;
        let result = catch_panic(|| {
            for provide in EditorRegistration::of(&*self.plugin).extensions {
                provide(extensions, id);
            }
        });
        self.extensions = match result {
            Ok(()) => ExtensionState::Present,
            Err(_) => ExtensionState::Failed,
        };
        if result.is_err() {
            extensions.remove_plugin(id);
        }
        let savers = extensions.get::<SavedFiles>();
        let savers = savers.filter(|saver| saver.plugin() == id);
        self.savers = savers.map(|saver| Arc::new(saver.share())).collect();
        result
    }

    /// Stops the plugin, whose destructors may panic.
    fn remove(self) {
        self.panels.into_iter().for_each(drop_safely);
        self.savers.into_iter().for_each(drop_safely);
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
        self.collect();
        Ok(())
    }

    fn uninstall(&mut self, id: &str) -> bool {
        let position = self.plugins.iter().position(|it| it.manifest.id == id);
        self.extensions.remove_plugin(id);
        let removed = position.map(|index| self.plugins.remove(index));
        self.collect();
        removed.map(Installed::remove).is_some()
    }

    fn is_installed(&self, id: &str) -> bool {
        self.plugins.iter().any(|it| it.manifest.id == id)
    }
}
