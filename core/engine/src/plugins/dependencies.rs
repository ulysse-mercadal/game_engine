use crate::PluginError;
use engine_api::Manifest;
use std::collections::HashSet;

/// Looks for plugins that can never start because they wait for each other.
///
/// # Arguments
///
/// * `manifests` - The plugins.
///
/// # Errors
///
/// Gives the ids of these plugins, if there are some.
pub fn find_cycle<'a>(manifests: impl Iterator<Item = &'a Manifest>) -> Result<(), PluginError> {
    let mut remaining: Vec<&Manifest> = manifests.collect();
    loop {
        let count = remaining.len();
        remove_ends(&mut remaining);
        if remaining.is_empty() {
            return Ok(());
        }
        if remaining.len() == count {
            let ids = remaining.iter().map(|manifest| manifest.id);
            return Err(PluginError::Cycle(ids.collect()));
        }
    }
}

/// Removes the plugins that cannot be part of a cycle: those that depend on none
/// of the others, or that none of the others depends on.
///
/// # Arguments
///
/// * `manifests` - The plugins.
fn remove_ends(manifests: &mut Vec<&Manifest>) {
    let ids: HashSet<_> = manifests.iter().map(|manifest| manifest.id).collect();
    manifests.retain(|manifest| manifest.dependencies.iter().any(|id| ids.contains(id)));
    let needed: HashSet<_> = manifests
        .iter()
        .flat_map(|manifest| manifest.dependencies.iter().copied())
        .collect();
    manifests.retain(|manifest| needed.contains(manifest.id));
}

/// Separates the plugins that can start, sorted so that dependencies come
/// first, from those that miss one.
///
/// # Arguments
///
/// * `plugins` - The plugins.
/// * `active` - Ids of those that already run.
/// * `manifest` - Gives the manifest of a plugin.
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
