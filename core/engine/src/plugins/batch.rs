use super::dependencies::{find_cycle, split_ready};
use super::{Footprint, Plugin, PluginState, Plugins};
use crate::PluginError;
use engine_api::ecs::{
    ComponentDescriptor, Phase, Resource, Schedule, SystemConfig, SystemId, World, catch_panic,
};
use engine_api::{Extensions, LogicPlugin, Manifest, Registration};
use std::collections::HashSet;
use std::sync::Arc;

/// Plugins to install together.
pub(super) struct Batch {
    ready: Vec<Candidate>,
    /// Plugins whose dependencies are not there.
    waiting: Vec<Candidate>,
}

struct Candidate {
    code: Arc<dyn LogicPlugin>,
    manifest: Manifest,
}

impl Batch {
    pub fn new(
        plugins: Vec<Arc<dyn LogicPlugin>>,
        installed: &Plugins,
    ) -> Result<Self, PluginError> {
        let candidates = plugins.into_iter().map(Candidate::new);
        let candidates: Vec<_> = candidates.collect::<Result<_, _>>()?;
        check_ids(&candidates)?;

        let is_replaced = |id| candidates.iter().any(|new| new.manifest.id == id);
        let kept = || {
            let known = installed.known.iter();
            known.filter(|plugin| !is_replaced(plugin.manifest.id))
        };
        let manifests = kept().map(|plugin| &plugin.manifest);
        find_cycle(manifests.chain(candidates.iter().map(|new| &new.manifest)))?;

        let active = kept().filter(|plugin| plugin.state == PluginState::Active);
        let active: HashSet<_> = active.map(|plugin| plugin.manifest.id).collect();
        let (ready, waiting) = split_ready(candidates, active, |new| &new.manifest);
        Ok(Self { ready, waiting })
    }

    /// Checks everything first, so that nothing changes on error.
    pub fn apply(
        self,
        plugins: &mut Plugins,
        world: &mut World,
        schedule: &mut Schedule,
    ) -> Result<(), PluginError> {
        let mut registrations = (self.ready.iter())
            .map(Candidate::register)
            .collect::<Result<Vec<_>, _>>()?;
        let ids: Vec<_> = self.ids().collect();
        plugins.check_resources(&ids, &registrations, world)?;
        let components = plugins.components_to_rebuild(&ids, &registrations)?;

        let components = world.prepare_components(&components)?;
        let removed = plugins.systems_of(&ids);
        let systems = swap_systems(schedule, &removed, &mut registrations)?;

        for id in &ids {
            plugins.take_footprint(id).remove_from_world(id, world);
        }
        world.commit_components(components);
        let started = self.ready.into_iter().zip(registrations).zip(systems);
        for ((candidate, registration), systems) in started {
            let footprint = add_to_world(registration, systems, candidate.manifest.id, world);
            plugins.set(candidate, PluginState::Active, footprint);
        }
        for candidate in self.waiting {
            let state = PluginState::Waiting(Vec::new());
            plugins.set(candidate, state, Footprint::default());
        }
        Ok(())
    }

    fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        let candidates = self.ready.iter().chain(&self.waiting);
        candidates.map(|candidate| candidate.manifest.id)
    }
}

impl Candidate {
    fn new(code: Arc<dyn LogicPlugin>) -> Result<Self, PluginError> {
        let manifest = catch_panic(|| code.manifest()).map_err(|message| PluginError::Panic {
            plugin: "unknown",
            message,
        })?;
        Ok(Self { code, manifest })
    }

    fn register(&self) -> Result<Registration, PluginError> {
        catch_panic(|| Registration::of(&*self.code)).map_err(|message| PluginError::Panic {
            plugin: self.manifest.id,
            message,
        })
    }
}

impl Plugins {
    /// Refuses a resource that belongs to the engine or to a plugin that stays.
    fn check_resources(
        &self,
        replaced: &[&str],
        registrations: &[Registration],
        world: &World,
    ) -> Result<(), PluginError> {
        let mut seen = HashSet::new();
        let resources = registrations.iter().flat_map(|new| &new.resources);
        for resource in resources.map(|resource| resource.id) {
            let owner = self.owner_of_resource(resource);
            let is_free = match owner {
                Some(owner) => replaced.contains(&owner),
                None => !world.has_resource(resource) && resource != Extensions::ID,
            };
            if !is_free || !seen.insert(resource) {
                let owner = owner.unwrap_or("engine");
                return Err(PluginError::ResourceConflict { resource, owner });
            }
        }
        Ok(())
    }

    fn owner_of_resource(&self, resource: &str) -> Option<&'static str> {
        let owner =
            (self.known.iter()).find(|plugin| plugin.footprint.resources.contains(&resource));
        owner.map(|plugin| plugin.manifest.id)
    }

    /// Components of the batch, except those that a plugin outside of it already
    /// uses with the same definition.
    fn components_to_rebuild(
        &self,
        replaced: &[&str],
        registrations: &[Registration],
    ) -> Result<Vec<ComponentDescriptor>, PluginError> {
        let mut components: Vec<ComponentDescriptor> = Vec::new();
        for new in registrations.iter().flat_map(|new| &new.components) {
            let user = self.user_of_component(new.id, replaced);
            if let Some((plugin, used)) = user {
                if !used.is_same_definition(new) {
                    return Err(PluginError::Outdated {
                        plugin,
                        component: new.id,
                    });
                }
                continue;
            }
            let is_known =
                |known: &ComponentDescriptor| known.id == new.id && known.is_same_definition(new);
            if !components.iter().any(is_known) {
                components.push(*new);
            }
        }
        Ok(components)
    }

    fn user_of_component(
        &self,
        component: &str,
        replaced: &[&str],
    ) -> Option<(&'static str, &ComponentDescriptor)> {
        let kept = (self.known.iter()).filter(|plugin| !replaced.contains(&plugin.manifest.id));
        kept.flat_map(|plugin| {
            let components = plugin.footprint.components.iter();
            components.map(|component| (plugin.manifest.id, component))
        })
        .find(|(_, used)| used.id == component)
    }

    fn systems_of(&self, ids: &[&str]) -> Vec<SystemId> {
        let plugins = self.known.iter();
        plugins
            .filter(|plugin| ids.contains(&plugin.manifest.id))
            .flat_map(|plugin| plugin.footprint.systems.iter().copied())
            .collect()
    }

    fn take_footprint(&mut self, id: &str) -> Footprint {
        match self.position(id) {
            Some(index) => std::mem::take(&mut self.known[index].footprint),
            None => Footprint::default(),
        }
    }

    fn set(&mut self, candidate: Candidate, state: PluginState, footprint: Footprint) {
        let position = self.position(candidate.manifest.id);
        let plugin = Plugin {
            code: candidate.code,
            manifest: candidate.manifest,
            state,
            footprint,
        };
        match position {
            Some(index) => self.known[index] = plugin,
            None => self.known.push(plugin),
        }
    }
}

fn check_ids(candidates: &[Candidate]) -> Result<(), PluginError> {
    let mut seen = HashSet::new();
    for candidate in candidates {
        if !seen.insert(candidate.manifest.id) {
            return Err(PluginError::DuplicateId(candidate.manifest.id));
        }
    }
    Ok(())
}

/// Returns the ids of the new systems, grouped by plugin.
fn swap_systems(
    schedule: &mut Schedule,
    removed: &[SystemId],
    registrations: &mut [Registration],
) -> Result<Vec<Vec<SystemId>>, PluginError> {
    let counts: Vec<_> = registrations.iter().map(|new| new.systems.len()).collect();
    let added: Vec<(Phase, SystemConfig)> = registrations
        .iter_mut()
        .flat_map(|new| new.systems.drain(..))
        .collect();
    let mut ids = schedule.swap(removed, added)?.into_iter();
    let groups = counts
        .into_iter()
        .map(|count| ids.by_ref().take(count).collect());
    Ok(groups.collect())
}

fn add_to_world(
    registration: Registration,
    systems: Vec<SystemId>,
    plugin: &'static str,
    world: &mut World,
) -> Footprint {
    let resources = registration
        .resources
        .iter()
        .map(|resource| resource.id)
        .collect();
    for resource in registration.resources {
        (resource.insert)(world);
    }
    let callbacks = registration.callbacks.into_iter().map(|subscribe| {
        subscribe(world).expect("observed components are registered along with the plugin")
    });
    let callbacks = callbacks.collect();
    let mut extensions = world
        .resource_mut::<Extensions>()
        .expect("the engine always has extensions");
    for provide in registration.extensions {
        provide(&mut extensions, plugin);
    }
    Footprint {
        components: registration.components,
        resources,
        systems,
        callbacks,
    }
}
