mod batch;
mod dependencies;

use crate::{Engine, Failure, PluginError};
use batch::Batch;
use ecs::{
    ComponentDescriptor, Definition, EcsError, GroupId, Host, Resource, Schedule, SubscriptionId,
    SystemId, World, catch_panic, drop_safely,
};
use engine_api::host::{AddGroup, Reset};
use engine_api::{Assets, Extensions, LogicPlugin, Manifest};
use std::sync::Arc;

/// What a plugin is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginState {
    Active,
    /// Waits for these plugins to be active.
    Waiting(Vec<&'static str>),
    /// Stopped after an error, until it is installed again.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginStatus {
    pub manifest: Manifest,
    pub state: PluginState,
}

/// Everything known about a plugin, active or not.
struct Plugin {
    code: Arc<dyn LogicPlugin>,
    manifest: Manifest,
    state: PluginState,
    /// Refused because of other plugins, and tried again when they change.
    is_refused: bool,
    /// Empty unless the plugin is active.
    footprint: Footprint,
}

/// What an active plugin added to the engine.
#[derive(Default)]
struct Footprint {
    definitions: Vec<Definition>,
    components: Vec<ComponentDescriptor>,
    resources: Vec<&'static str>,
    /// Put the resources of the game back to their first value.
    resets: Vec<Reset>,
    systems: Vec<SystemId>,
    callbacks: Vec<SubscriptionId>,
    groups: Vec<GroupId>,
    /// Groups that clash with those of another plugin.
    refused_groups: Vec<AddGroup>,
}

#[derive(Default)]
pub(crate) struct Plugins {
    known: Vec<Plugin>,
    /// What the program itself shares with the plugins.
    definitions: Vec<Definition>,
}

impl Engine {
    /// Declares types that the program itself exchanges with plugins, such as the
    /// extension points that it reads. Plugins that were built against other versions of
    /// them are then refused, so this comes before the first installation.
    ///
    /// # Arguments
    ///
    /// * `definitions` - The types.
    pub fn share(&mut self, definitions: impl IntoIterator<Item = Definition>) {
        self.plugins.definitions.extend(definitions);
    }

    /// Installs plugins, or replaces those with the same id. Component data is
    /// kept, and migrated if its definition changed.
    ///
    /// Either every plugin is installed, or nothing changes. A plugin whose
    /// dependencies are missing is kept aside, and starts once they are there.
    ///
    /// Events that were not read yet are dropped, since they could be of a type
    /// that changed.
    ///
    /// # Arguments
    ///
    /// * `plugins` - The plugins.
    ///
    /// # Errors
    ///
    /// Fails if a plugin panics while it tells what it brings, if two have the same id,
    /// if one clashes with another one or with the engine, if plugins or systems wait
    /// for each other, or if a component cannot be migrated. A plugin that only fails
    /// while it starts is not an error: its state is then [`PluginState::Failed`].
    pub fn install(&mut self, plugins: Vec<Box<dyn LogicPlugin>>) -> Result<(), PluginError> {
        self.replace(&[], plugins)
    }

    /// Uninstalls the plugins `removed` and installs `added` in one go. See
    /// [`Engine::install`].
    ///
    /// # Arguments
    ///
    /// * `removed` - Ids of the plugins to remove.
    /// * `added` - The plugins to install.
    ///
    /// # Errors
    ///
    /// Fails for the same reasons as [`Engine::install`].
    pub fn replace(
        &mut self,
        removed: &[&str],
        added: Vec<Box<dyn LogicPlugin>>,
    ) -> Result<(), PluginError> {
        self.install_shared(removed, added.into_iter().map(Arc::from).collect())
    }

    /// The same as [`Engine::replace`], for plugins that another engine may also use.
    ///
    /// # Arguments
    ///
    /// * `removed` - Ids of the plugins to remove.
    /// * `added` - The plugins to install.
    fn install_shared(
        &mut self,
        removed: &[&str],
        added: Vec<Arc<dyn LogicPlugin>>,
    ) -> Result<(), PluginError> {
        if !self.world.has_resource(Extensions::ID) {
            self.world.insert_resource(Extensions::default());
        }
        self.plugins
            .install(added, removed, &mut self.world, &mut self.schedule)?;
        self.plugins.retry_refused();
        self.plugins.settle(&mut self.world, &mut self.schedule);
        Ok(())
    }

    /// Stops a plugin and forgets it. Its components stay in the world. Returns `false`
    /// if there is no such plugin.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the plugin.
    pub fn uninstall(&mut self, id: &str) -> bool {
        let Some(index) = self.plugins.position(id) else {
            return false;
        };
        self.plugins
            .deactivate(index, &mut self.world, &mut self.schedule);
        drop_safely(self.plugins.known.remove(index));
        self.plugins.retry_refused();
        self.plugins.settle(&mut self.world, &mut self.schedule);
        true
    }

    /// Another engine with the same plugins and the same files, but without any entity. Each
    /// one then lives on its own.
    ///
    /// # Errors
    ///
    /// Fails for the same reasons as [`Engine::install`], even because of a plugin that
    /// is refused or stopped in this engine.
    pub fn twin(&self) -> Result<Self, PluginError> {
        let mut twin = Self::default();
        twin.share(self.plugins.definitions.iter().copied());
        let folder = self.world.resource::<Assets>().map(|it| it.folder.clone());
        let assets = twin.world.resource_mut::<Assets>();
        if let (Some(folder), Some(mut assets)) = (folder, assets) {
            assets.folder = folder;
        }
        let plugins = self.plugins.known.iter().map(|plugin| plugin.code.clone());
        twin.install_shared(&[], plugins.collect())?;
        Ok(twin)
    }

    /// Every known plugin, with what it is doing.
    pub fn plugins(&self) -> impl Iterator<Item = PluginStatus> + '_ {
        self.plugins.known.iter().map(|plugin| PluginStatus {
            manifest: plugin.manifest.clone(),
            state: plugin.state.clone(),
        })
    }

    /// What a plugin is doing. `None` if it is not known.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the plugin.
    pub fn plugin_state(&self, id: &str) -> Option<&PluginState> {
        let index = self.plugins.position(id)?;
        Some(&self.plugins.known[index].state)
    }
}

impl Plugins {
    /// Installs plugins, and stops those that cannot start. Even a refused plugin can
    /// panic, when it is dropped.
    ///
    /// # Arguments
    ///
    /// * `added` - The plugins to install.
    /// * `removed` - Ids of the plugins to remove.
    /// * `world` - The world of the engine.
    /// * `schedule` - The systems of the engine.
    fn install(
        &mut self,
        added: Vec<Arc<dyn LogicPlugin>>,
        removed: &[&str],
        world: &mut World,
        schedule: &mut Schedule,
    ) -> Result<(), PluginError> {
        let install = || Batch::new(added, removed, self)?.apply(self, world, schedule);
        let result = catch_panic(install);
        let failures = result.unwrap_or_else(|message| Err(PluginError::unknown(message)))?;
        for (id, reason) in failures {
            self.stop_failed(id, reason, world, schedule);
        }
        Ok(())
    }

    /// Id of the plugin that owns the code that failed. `None` if no active plugin
    /// does.
    ///
    /// # Arguments
    ///
    /// * `failure` - What went wrong.
    pub fn responsible_for(&self, failure: &Failure) -> Option<&'static str> {
        if let Failure::Extension(failure) = failure {
            return Some(failure.plugin);
        }
        let owns = |footprint: &Footprint| match failure {
            Failure::System(failure) => footprint.systems.contains(&failure.id),
            Failure::Callback(failure) => failure
                .id
                .is_some_and(|id| footprint.callbacks.contains(&id)),
            Failure::Extension(_) => false,
        };
        let plugin = self.known.iter().find(|plugin| owns(&plugin.footprint));
        plugin.map(|plugin| plugin.manifest.id)
    }

    /// See [`Engine::restart`]. A plugin that panics is stopped.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the engine.
    /// * `schedule` - The systems of the engine.
    pub fn restart(&mut self, world: &mut World, schedule: &mut Schedule) {
        let mut failures = Vec::new();
        for plugin in &self.known {
            let resets = &plugin.footprint.resets;
            let result = catch_panic(|| resets.iter().for_each(|reset| reset(world)));
            failures.extend(result.err().map(|message| (plugin.manifest.id, message)));
        }
        self.fail(failures, world, schedule);
    }

    /// Stops plugins after an error, and those that depend on them. Only the
    /// first reason is kept for each one.
    ///
    /// # Arguments
    ///
    /// * `failures` - Id of each plugin, with what went wrong.
    /// * `world` - The world of the engine.
    /// * `schedule` - The systems of the engine.
    pub fn fail(
        &mut self,
        failures: Vec<(&str, String)>,
        world: &mut World,
        schedule: &mut Schedule,
    ) {
        for (id, reason) in failures {
            self.stop_failed(id, reason, world, schedule);
        }
        self.settle(world, schedule);
    }

    /// Stops a plugin after an error, if it runs.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the plugin.
    /// * `reason` - What went wrong.
    /// * `world` - The world of the engine.
    /// * `schedule` - The systems of the engine.
    fn stop_failed(
        &mut self,
        id: &str,
        reason: String,
        world: &mut World,
        schedule: &mut Schedule,
    ) {
        if let Some(index) = self.position(id)
            && self.known[index].state == PluginState::Active
        {
            self.deactivate(index, world, schedule);
            self.known[index].state = PluginState::Failed(reason);
        }
    }

    /// Position of a plugin in the list.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the plugin.
    fn position(&self, id: &str) -> Option<usize> {
        self.known
            .iter()
            .position(|plugin| plugin.manifest.id == id)
    }

    /// Whether a plugin runs.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the plugin.
    fn is_active(&self, id: &str) -> bool {
        self.position(id)
            .is_some_and(|index| self.known[index].state == PluginState::Active)
    }

    /// The plugins that one needs and that do not run.
    ///
    /// # Arguments
    ///
    /// * `manifest` - The plugin that needs them.
    fn missing_dependencies(&self, manifest: &Manifest) -> Vec<&'static str> {
        let dependencies = manifest.dependencies.iter().copied();
        dependencies.filter(|id| !self.is_active(id)).collect()
    }

    /// Stops the plugins that lost a dependency and starts those that were only
    /// waiting, until nothing changes.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the engine.
    /// * `schedule` - The systems of the engine.
    fn settle(&mut self, world: &mut World, schedule: &mut Schedule) {
        while self.stop_orphan(world, schedule) || self.start_waiting(world, schedule) {}
        self.retry_groups(world);
    }

    /// Creates the groups that were refused because of a plugin that is gone. They were
    /// accepted before, up to the clash, so another error is not possible.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the engine.
    fn retry_groups(&mut self, world: &mut World) {
        for plugin in &mut self.known {
            let refused = std::mem::take(&mut plugin.footprint.refused_groups);
            for group in refused {
                let _ = plugin.footprint.add_group(group, world);
            }
        }
    }

    /// Stops one plugin that lost a dependency. Returns `false` if there is none.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the engine.
    /// * `schedule` - The systems of the engine.
    fn stop_orphan(&mut self, world: &mut World, schedule: &mut Schedule) -> bool {
        let orphan = self.known.iter().position(|plugin| {
            plugin.state == PluginState::Active
                && !self.missing_dependencies(&plugin.manifest).is_empty()
        });
        let Some(index) = orphan else {
            return false;
        };
        self.deactivate(index, world, schedule);
        true
    }

    /// Starts one plugin whose dependencies are there. Returns `false` if there is
    /// none.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the engine.
    /// * `schedule` - The systems of the engine.
    fn start_waiting(&mut self, world: &mut World, schedule: &mut Schedule) -> bool {
        let ready = self.known.iter().position(|plugin| {
            matches!(plugin.state, PluginState::Waiting(_))
                && self.missing_dependencies(&plugin.manifest).is_empty()
        });
        let Some(index) = ready else {
            self.refresh_waiting();
            return false;
        };
        let code = self.known[index].code.clone();
        if let Err(error) = self.install(vec![code], &[], world, schedule) {
            let plugin = &mut self.known[index];
            plugin.state = PluginState::Failed(error.to_string());
            plugin.is_refused = !matches!(error, PluginError::Panic { .. });
        }
        true
    }

    fn retry_refused(&mut self) {
        for plugin in self.known.iter_mut().filter(|plugin| plugin.is_refused) {
            plugin.is_refused = false;
            plugin.state = PluginState::Waiting(Vec::new());
        }
    }

    fn refresh_waiting(&mut self) {
        for index in 0..self.known.len() {
            if matches!(self.known[index].state, PluginState::Waiting(_)) {
                let missing = self.missing_dependencies(&self.known[index].manifest);
                self.known[index].state = PluginState::Waiting(missing);
            }
        }
    }

    /// Stops a plugin and removes what it added, except its components. It stays in the
    /// list, as waiting.
    ///
    /// # Arguments
    ///
    /// * `index` - Position of the plugin in the list.
    /// * `world` - The world of the engine.
    /// * `schedule` - The systems of the engine.
    fn deactivate(&mut self, index: usize, world: &mut World, schedule: &mut Schedule) {
        let plugin = &mut self.known[index];
        plugin.state = PluginState::Waiting(Vec::new());
        let footprint = std::mem::take(&mut plugin.footprint);
        schedule.remove(&footprint.systems);
        footprint.remove_from_world(plugin.manifest.id, world);
        footprint.discard();
    }
}

impl Footprint {
    /// Groups are only there for speed, so a clash is not an error: the first
    /// plugin wins.
    ///
    /// # Arguments
    ///
    /// * `group` - What creates the group.
    /// * `world` - The world of the engine.
    fn add_group(&mut self, group: AddGroup, world: &mut World) -> Result<(), EcsError> {
        match group(world) {
            Ok(id) => self.groups.push(id),
            Err(EcsError::GroupConflict(_)) => self.refused_groups.push(group),
            Err(error) => return Err(error),
        }
        Ok(())
    }

    /// Removes what a plugin added, except its components and its systems.
    ///
    /// # Arguments
    ///
    /// * `plugin` - Id of the plugin.
    /// * `world` - The world of the engine.
    fn remove_from_world(&self, plugin: &str, world: &mut World) {
        for callback in &self.callbacks {
            world.unsubscribe(*callback);
        }
        for group in &self.groups {
            world.ungroup(*group);
        }
        for resource in &self.resources {
            world.remove_resource_by_id(resource);
        }
        if let Some(mut extensions) = world.resource_mut::<Extensions>() {
            extensions.remove_plugin(plugin);
        }
    }

    /// Drops what is left once it was removed from the world. The first values of the
    /// resources may panic, so each one is dropped on its own.
    fn discard(self) {
        self.resets.into_iter().for_each(drop_safely);
    }
}
