mod batch;
mod dependencies;

use crate::{Engine, Failure, PluginError};
use batch::Batch;
use engine_api::ecs::{ComponentDescriptor, Schedule, SubscriptionId, SystemId, World};
use engine_api::{Extensions, LogicPlugin, Manifest};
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
    /// Empty unless the plugin is active.
    footprint: Footprint,
}

/// What an active plugin added to the engine.
#[derive(Default)]
struct Footprint {
    components: Vec<ComponentDescriptor>,
    resources: Vec<&'static str>,
    systems: Vec<SystemId>,
    callbacks: Vec<SubscriptionId>,
}

#[derive(Default)]
pub(crate) struct Plugins {
    known: Vec<Plugin>,
}

impl Engine {
    /// Installs plugins, or replaces those with the same id. Component data is
    /// kept, and migrated if its definition changed.
    ///
    /// Either every plugin is installed, or nothing changes. A plugin whose
    /// dependencies are missing is kept aside, and starts once they are there.
    pub fn install(&mut self, plugins: Vec<Box<dyn LogicPlugin>>) -> Result<(), PluginError> {
        // Queued events and changes could hold values of the replaced plugins.
        self.world.flush();
        self.world.clear_events();

        let plugins = plugins.into_iter().map(Arc::from).collect();
        let batch = Batch::new(plugins, &self.plugins)?;
        batch.apply(&mut self.plugins, &mut self.world, &mut self.schedule)?;
        self.plugins.settle(&mut self.world, &mut self.schedule);
        Ok(())
    }

    /// Stops a plugin and forgets it. Its components stay in the world.
    pub fn uninstall(&mut self, id: &str) -> bool {
        let Some(index) = self.plugins.position(id) else {
            return false;
        };
        self.plugins
            .deactivate(index, &mut self.world, &mut self.schedule);
        self.plugins.known.remove(index);
        self.plugins.settle(&mut self.world, &mut self.schedule);
        true
    }

    pub fn plugins(&self) -> impl Iterator<Item = PluginStatus> + '_ {
        self.plugins.known.iter().map(|plugin| PluginStatus {
            manifest: plugin.manifest.clone(),
            state: plugin.state.clone(),
        })
    }

    pub fn plugin_state(&self, id: &str) -> Option<&PluginState> {
        let index = self.plugins.position(id)?;
        Some(&self.plugins.known[index].state)
    }
}

impl Plugins {
    /// Id of the active plugin that owns the code that failed.
    pub fn responsible_for(&self, failure: &Failure) -> Option<&'static str> {
        let owns = |footprint: &Footprint| match failure {
            Failure::System(failure) => footprint.systems.contains(&failure.id),
            Failure::Callback(failure) => failure
                .id
                .is_some_and(|id| footprint.callbacks.contains(&id)),
        };
        let plugin = self.known.iter().find(|plugin| owns(&plugin.footprint));
        plugin.map(|plugin| plugin.manifest.id)
    }

    /// Stops a plugin after an error, and those that depend on it.
    pub fn fail(&mut self, id: &str, reason: String, world: &mut World, schedule: &mut Schedule) {
        let Some(index) = self.position(id) else {
            return;
        };
        self.deactivate(index, world, schedule);
        self.known[index].state = PluginState::Failed(reason);
        self.settle(world, schedule);
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.known
            .iter()
            .position(|plugin| plugin.manifest.id == id)
    }

    fn is_active(&self, id: &str) -> bool {
        self.position(id)
            .is_some_and(|index| self.known[index].state == PluginState::Active)
    }

    fn missing_dependencies(&self, manifest: &Manifest) -> Vec<&'static str> {
        let dependencies = manifest.dependencies.iter().copied();
        dependencies.filter(|id| !self.is_active(id)).collect()
    }

    /// Stops the plugins that lost a dependency and starts those that were only
    /// waiting, until nothing changes.
    fn settle(&mut self, world: &mut World, schedule: &mut Schedule) {
        while self.stop_orphan(world, schedule) || self.start_waiting(world, schedule) {}
    }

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
        let started =
            Batch::new(vec![code], self).and_then(|batch| batch.apply(self, world, schedule));
        if let Err(error) = started {
            self.known[index].state = PluginState::Failed(error.to_string());
        }
        true
    }

    fn refresh_waiting(&mut self) {
        for index in 0..self.known.len() {
            if matches!(self.known[index].state, PluginState::Waiting(_)) {
                let missing = self.missing_dependencies(&self.known[index].manifest);
                self.known[index].state = PluginState::Waiting(missing);
            }
        }
    }

    /// Takes a plugin out of the engine. Its components are kept.
    fn deactivate(&mut self, index: usize, world: &mut World, schedule: &mut Schedule) {
        let plugin = &mut self.known[index];
        plugin.state = PluginState::Waiting(Vec::new());
        let footprint = std::mem::take(&mut plugin.footprint);
        schedule.remove(&footprint.systems);
        footprint.remove_from_world(plugin.manifest.id, world);
    }
}

impl Footprint {
    fn remove_from_world(&self, plugin: &str, world: &mut World) {
        for callback in &self.callbacks {
            world.unsubscribe(*callback);
        }
        for resource in &self.resources {
            world.remove_resource_by_id(resource);
        }
        if let Some(mut extensions) = world.resource_mut::<Extensions>() {
            extensions.remove_plugin(plugin);
        }
    }
}
