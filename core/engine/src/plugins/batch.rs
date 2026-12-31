use super::dependencies::{find_cycle, split_ready};
use super::{Footprint, Plugin, PluginState, Plugins};
use crate::PluginError;
use ecs::{
    ComponentDescriptor, Definition, Host, Phase, Schedule, SystemConfig, SystemId, World,
    catch_panic, drop_safely,
};
use engine_api::host::Registration;
use engine_api::{Extensions, LogicPlugin, Manifest};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Plugins to install together.
pub(super) struct Batch {
    ready: Vec<Candidate>,
    /// Plugins whose dependencies are not there.
    waiting: Vec<Candidate>,
    /// Plugins to uninstall at the same time.
    removed: Vec<&'static str>,
}

struct Candidate {
    code: Arc<dyn LogicPlugin>,
    manifest: Manifest,
}

impl Batch {
    /// Sorts what has to be done, and refuses what can never work.
    ///
    /// # Arguments
    ///
    /// * `plugins` - The plugins to install.
    /// * `removed` - Ids of the plugins to remove.
    /// * `installed` - The plugins that are already there.
    ///
    /// # Errors
    ///
    /// Fails if a plugin does not give its manifest, if two have the same id, or if
    /// some wait for each other.
    pub fn new(
        plugins: Vec<Arc<dyn LogicPlugin>>,
        removed: &[&str],
        installed: &Plugins,
    ) -> Result<Self, PluginError> {
        let candidates = plugins.into_iter().map(Candidate::new);
        let candidates: Vec<_> = candidates.collect::<Result<_, _>>()?;
        check_ids(&candidates)?;

        let is_replaced =
            |id| removed.contains(&id) || candidates.iter().any(|new| new.manifest.id == id);
        let kept = || {
            let known = installed.known.iter();
            known.filter(|plugin| !is_replaced(plugin.manifest.id))
        };
        let manifests = kept().map(|plugin| &plugin.manifest);
        find_cycle(manifests.chain(candidates.iter().map(|new| &new.manifest)))?;

        let active = kept().filter(|plugin| plugin.state == PluginState::Active);
        let active: HashSet<_> = active.map(|plugin| plugin.manifest.id).collect();
        let (ready, waiting) = split_ready(candidates, active, |new| &new.manifest);
        let known = installed.known.iter().map(|plugin| plugin.manifest.id);
        let added: HashSet<_> = (ready.iter().chain(&waiting))
            .map(|new| new.manifest.id)
            .collect();
        Ok(Self {
            ready,
            waiting,
            removed: known
                .filter(|id| removed.contains(id) && !added.contains(id))
                .collect(),
        })
    }

    /// Checks everything first, so that no plugin changes on error. Returns the plugins
    /// that could not start all the same, which are to be stopped. The pending changes
    /// of the world are applied before the plugins are swapped, because they could need
    /// those that are about to go. They stay applied even if a component cannot be
    /// migrated or the systems cannot be ordered.
    ///
    /// # Arguments
    ///
    /// * `plugins` - The plugins of the engine.
    /// * `world` - The world of the engine.
    /// * `schedule` - The systems of the engine.
    ///
    /// # Errors
    ///
    /// Fails if a plugin panics while it registers, if it clashes with another one or
    /// with the engine, if a component cannot be migrated, or if systems wait for each
    /// other.
    pub fn apply(
        self,
        plugins: &mut Plugins,
        world: &mut World,
        schedule: &mut Schedule,
    ) -> Result<Vec<Failed>, PluginError> {
        let mut registrations = (self.ready.iter())
            .map(Candidate::register)
            .collect::<Result<Vec<_>, _>>()?;
        let ids: Vec<_> = self.ids().collect();
        let new: Vec<_> = self.new_ids().zip(&registrations).collect();
        plugins.check_shared(&new)?;
        plugins.check_definitions(&ids, &new)?;
        plugins.check_resources(&ids, &new, world)?;
        let components = plugins.components_to_rebuild(&ids, &new)?;

        world.set_closed(true);
        world.flush();
        world.set_closed(false);
        let components = world.prepare_components(&components)?;
        let removed = plugins.systems_of(&ids);
        let systems = swap_systems(schedule, &removed, &mut registrations)?;

        world.clear_events();
        for id in &ids {
            let footprint = plugins.take_footprint(id);
            footprint.remove_from_world(id, world);
            footprint.discard();
        }
        world.commit_components(components);
        let mut failures = Vec::new();
        let started = self.ready.into_iter().zip(registrations).zip(systems);
        for ((candidate, registration), systems) in started {
            let failure = candidate.start(registration, systems, plugins, world);
            failures.extend(failure);
        }
        for candidate in self.waiting {
            let state = PluginState::Waiting(Vec::new());
            plugins.set(candidate, state, Footprint::default());
        }
        for id in self.removed {
            plugins.forget(id);
        }
        Ok(failures)
    }

    /// Every plugin whose installed version goes away.
    fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        let waiting = self.waiting.iter().map(|candidate| candidate.manifest.id);
        let removed = self.removed.iter().copied();
        self.new_ids().chain(waiting).chain(removed)
    }

    /// Plugins about to start, in order.
    fn new_ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.ready.iter().map(|candidate| candidate.manifest.id)
    }
}

impl Candidate {
    /// Asks a plugin who it is.
    ///
    /// # Arguments
    ///
    /// * `code` - The plugin.
    fn new(code: Arc<dyn LogicPlugin>) -> Result<Self, PluginError> {
        let manifest = catch_panic(|| code.manifest()).map_err(PluginError::unknown)?;
        Ok(Self { code, manifest })
    }

    fn register(&self) -> Result<Registration, PluginError> {
        catch_panic(|| Registration::of(&*self.code)).map_err(|message| PluginError::Panic {
            plugin: self.manifest.id,
            message,
        })
    }

    /// Adds the plugin to the engine, with what it declared. Returns its id and why it failed, if
    /// it did. Even then the plugin is kept, so that what it added can be removed.
    ///
    /// # Arguments
    ///
    /// * `registration` - What the plugin declared.
    /// * `systems` - Its systems, already in the schedule.
    /// * `plugins` - The plugins of the engine.
    /// * `world` - The world of the engine.
    fn start(
        self,
        registration: Registration,
        systems: Vec<SystemId>,
        plugins: &mut Plugins,
        world: &mut World,
    ) -> Option<Failed> {
        let id = self.manifest.id;
        let mut footprint = Footprint {
            systems,
            ..Footprint::default()
        };
        let started = catch_panic(|| footprint.fill(registration, id, world));
        plugins.set(self, PluginState::Active, footprint);
        let message = started.and_then(|result| result).err()?;
        Some((id, message))
    }
}

/// Id of a plugin, and why it failed.
type Failed = (&'static str, String);

/// Plugins about to start, with what they declare.
type New<'a> = [(&'static str, &'a Registration)];

impl Plugins {
    /// Refuses plugins that were not built against the same types as the program.
    ///
    /// # Arguments
    ///
    /// * `new` - Id of each new plugin, with what it declared.
    fn check_shared(&self, new: &New<'_>) -> Result<(), PluginError> {
        for (plugin, registration) in new {
            let differs = |new: &&Definition| {
                let mut shared = self.definitions.iter();
                shared.any(|shared| shared.is_other_version_of(new))
            };
            if let Some(definition) = registration.definitions.iter().find(differs) {
                return Err(PluginError::Outdated {
                    definition: definition.name,
                    plugin,
                });
            }
        }
        Ok(())
    }

    /// Refuses plugins that would exchange data through different versions of a
    /// type, which happens when only some of them could be rebuilt.
    ///
    /// # Arguments
    ///
    /// * `replaced` - Ids of the plugins that the batch replaces or removes.
    /// * `new` - Id of each new plugin, with what it declared.
    fn check_definitions(&self, replaced: &[&str], new: &New<'_>) -> Result<(), PluginError> {
        let kept = self.kept(replaced).flat_map(|plugin| {
            let definitions = plugin.footprint.definitions.iter();
            definitions.map(|definition| (plugin.manifest.id, definition))
        });
        let new = new
            .iter()
            .flat_map(|(id, new)| new.definitions.iter().map(|definition| (*id, definition)));

        let mut seen = HashMap::new();
        for (plugin, definition) in kept.chain(new) {
            let key = (definition.kind, definition.name);
            let (other, schema) = *seen.entry(key).or_insert((plugin, definition.schema));
            if schema != definition.schema {
                return Err(PluginError::Mismatch {
                    definition: definition.name,
                    plugins: [other, plugin],
                });
            }
        }
        Ok(())
    }

    /// Plugins that the batch does not touch.
    ///
    /// # Arguments
    ///
    /// * `replaced` - Ids of the plugins that the batch replaces or removes.
    fn kept<'a>(&'a self, replaced: &'a [&str]) -> impl Iterator<Item = &'a Plugin> {
        let known = self.known.iter();
        known.filter(|plugin| !replaced.contains(&plugin.manifest.id))
    }

    /// Refuses a resource that belongs to the engine or to another plugin.
    ///
    /// # Arguments
    ///
    /// * `replaced` - Ids of the plugins that the batch replaces or removes.
    /// * `new` - Id of each new plugin, with what it declared.
    /// * `world` - The world of the engine.
    fn check_resources(
        &self,
        replaced: &[&str],
        new: &New<'_>,
        world: &World,
    ) -> Result<(), PluginError> {
        let mut owners = HashMap::new();
        for plugin in self.kept(replaced) {
            let resources = plugin.footprint.resources.iter();
            owners.extend(resources.map(|resource| (*resource, plugin.manifest.id)));
        }
        let going_away: HashSet<_> = (self.known.iter())
            .filter(|plugin| replaced.contains(&plugin.manifest.id))
            .flat_map(|plugin| plugin.footprint.resources.iter().copied())
            .collect();

        for (plugin, registration) in new {
            for resource in registration.resources.iter().map(|resource| resource.id) {
                let owner = owners.insert(resource, plugin);
                let is_foreign = world.has_resource(resource) && !going_away.contains(resource);
                if let Some(owner) = owner.or(is_foreign.then_some("engine")) {
                    return Err(PluginError::ResourceConflict { resource, owner });
                }
            }
        }
        Ok(())
    }

    /// Components of the batch, except those that a plugin outside of it already uses.
    /// Their definitions were compared before, but such a plugin may still know the
    /// component under another id, which is refused.
    ///
    /// # Arguments
    ///
    /// * `replaced` - Ids of the plugins that the batch replaces or removes.
    /// * `new` - Id of each new plugin, with what it declared.
    fn components_to_rebuild(
        &self,
        replaced: &[&str],
        new: &New<'_>,
    ) -> Result<Vec<ComponentDescriptor>, PluginError> {
        let mut components: Vec<ComponentDescriptor> = Vec::new();
        for (plugin, registration) in new {
            for component in &registration.components {
                let user = self.user_of_type(component, replaced);
                match user {
                    Some((_, used)) if used.id == component.id => {}
                    Some((user, _)) => {
                        return Err(PluginError::Mismatch {
                            definition: component.id,
                            plugins: [user, plugin],
                        });
                    }
                    None if components.iter().any(|known| known.id == component.id) => {}
                    None => components.push(*component),
                }
            }
        }
        Ok(components)
    }

    /// A plugin outside of the batch that uses a component, with the definition that it
    /// has.
    ///
    /// # Arguments
    ///
    /// * `component` - The component.
    /// * `replaced` - Ids of the plugins that the batch replaces or removes.
    fn user_of_type(
        &self,
        component: &ComponentDescriptor,
        replaced: &[&str],
    ) -> Option<(&'static str, &ComponentDescriptor)> {
        self.known
            .iter()
            .filter(|plugin| !replaced.contains(&plugin.manifest.id))
            .flat_map(|plugin| {
                let components = plugin.footprint.components.iter();
                components.map(|component| (plugin.manifest.id, component))
            })
            .find(|(_, used)| used.is_same_type(component))
    }

    /// The systems of some plugins.
    ///
    /// # Arguments
    ///
    /// * `ids` - Ids of the plugins.
    fn systems_of(&self, ids: &[&str]) -> Vec<SystemId> {
        let plugins = self.known.iter();
        plugins
            .filter(|plugin| ids.contains(&plugin.manifest.id))
            .flat_map(|plugin| plugin.footprint.systems.iter().copied())
            .collect()
    }

    /// Takes what a plugin added. Empty if it is not known.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the plugin.
    fn take_footprint(&mut self, id: &str) -> Footprint {
        match self.position(id) {
            Some(index) => std::mem::take(&mut self.known[index].footprint),
            None => Footprint::default(),
        }
    }

    /// Adds a plugin to the list, or replaces the one with the same id.
    ///
    /// # Arguments
    ///
    /// * `candidate` - The plugin.
    /// * `state` - What it is doing.
    /// * `footprint` - What it added.
    fn set(&mut self, candidate: Candidate, state: PluginState, footprint: Footprint) {
        let position = self.position(candidate.manifest.id);
        let plugin = Plugin {
            code: candidate.code,
            manifest: candidate.manifest,
            state,
            is_refused: false,
            footprint,
        };
        match position {
            Some(index) => drop_safely(std::mem::replace(&mut self.known[index], plugin)),
            None => self.known.push(plugin),
        }
    }

    /// Takes a plugin out of the list.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the plugin.
    fn forget(&mut self, id: &str) {
        if let Some(index) = self.position(id) {
            drop_safely(self.known.remove(index));
        }
    }
}

/// Refuses two plugins with the same id.
///
/// # Arguments
///
/// * `candidates` - The plugins to install.
fn check_ids(candidates: &[Candidate]) -> Result<(), PluginError> {
    let mut seen = HashSet::new();
    for candidate in candidates {
        if !seen.insert(candidate.manifest.id) {
            return Err(PluginError::DuplicateId(candidate.manifest.id));
        }
    }
    Ok(())
}

/// Replaces the systems of the schedule, which stays as it was on error. Returns the
/// ids of the new ones, grouped by plugin.
///
/// # Arguments
///
/// * `schedule` - The systems of the engine.
/// * `removed` - The systems to remove.
/// * `registrations` - What each plugin declared, whose systems are taken.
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

impl Footprint {
    /// Adds what the plugin declared to the world. On error, the footprint still
    /// tells what has to be removed.
    ///
    /// # Arguments
    ///
    /// * `registration` - What the plugin declared.
    /// * `plugin` - Id of the plugin.
    /// * `world` - The world of the engine.
    fn fill(
        &mut self,
        registration: Registration,
        plugin: &'static str,
        world: &mut World,
    ) -> Result<(), String> {
        self.definitions = registration.definitions;
        self.components = registration.components;
        self.resets = registration.resets;
        for resource in registration.resources {
            self.resources.push(resource.id);
            world.declare_resource(resource.id);
            (resource.insert)(world);
        }
        for declare in registration.events {
            declare(world);
        }
        for group in registration.groups {
            self.add_group(group, world)
                .map_err(|error| error.to_string())?;
        }
        for subscribe in registration.callbacks {
            let callback = subscribe(world).map_err(|error| error.to_string())?;
            self.callbacks.push(callback);
        }
        let mut extensions = world
            .resource_mut::<Extensions>()
            .ok_or("the extensions are missing")?;
        for provide in registration.extensions {
            provide(&mut extensions, plugin);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecs::Resource;
    use engine_api::LogicRegistrar;

    #[derive(Resource)]
    #[resource(id = "test.cache")]
    struct Cache;

    struct CachePlugin;

    impl LogicPlugin for CachePlugin {
        fn manifest(&self) -> Manifest {
            Manifest::new("cache", "1.0.0")
        }

        fn register(&self, registrar: &mut LogicRegistrar) {
            registrar.resource(Cache);
        }
    }

    #[test]
    fn plugin_that_only_started_in_part_can_be_removed() {
        let mut world = World::new();
        world.insert_resource(Extensions::default());
        let mut registration = Registration::of(&CachePlugin);
        let broken = |_: &mut World| panic!("no such event");
        registration.callbacks.push(Box::new(broken));

        let mut footprint = Footprint::default();
        let started = catch_panic(|| footprint.fill(registration, "cache", &mut world));
        assert_eq!(started, Err("no such event".to_owned()));
        assert!(world.has_resource(Cache::ID));
        footprint.remove_from_world("cache", &mut world);
        assert!(!world.has_resource(Cache::ID));
    }
}
