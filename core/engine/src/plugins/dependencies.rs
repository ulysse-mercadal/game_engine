use crate::PluginError;
use engine_api::Manifest;
use std::collections::HashSet;

/// Fails if some plugins can never start because they wait for each other.
pub fn find_cycle<'a>(manifests: impl Iterator<Item = &'a Manifest>) -> Result<(), PluginError> {
    let mut remaining: Vec<&Manifest> = manifests.collect();
    loop {
        let ids: HashSet<_> = remaining.iter().map(|manifest| manifest.id).collect();
        let count = remaining.len();
        remaining.retain(|manifest| manifest.dependencies.iter().any(|id| ids.contains(id)));
        if remaining.is_empty() {
            return Ok(());
        }
        if remaining.len() == count {
            let ids = remaining.iter().map(|manifest| manifest.id);
            return Err(PluginError::Cycle(ids.collect()));
        }
    }
}

/// Separates the plugins that can start, sorted so that dependencies come
/// first, from those that miss one.
pub fn split_ready<T>(
    mut plugins: Vec<T>,
    mut active: HashSet<&'static str>,
    manifest: impl Fn(&T) -> &Manifest,
) -> (Vec<T>, Vec<T>) {
    let mut ready = Vec::new();
    loop {
        let next = plugins.iter().position(|plugin| {
            let dependencies = &manifest(plugin).dependencies;
            dependencies.iter().all(|id| active.contains(id))
        });
        let Some(next) = next else {
            return (ready, plugins);
        };
        let plugin = plugins.remove(next);
        active.insert(manifest(&plugin).id);
        ready.push(plugin);
    }
}
