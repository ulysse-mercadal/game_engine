use edit_mesh_types::Weights;
use engine_api::Assets;
use modeling_types::{Modified, ModifiedMeshes};
use scene_types::Mesh;
use skeleton_types::{Influence, Influences};
use std::collections::HashMap;
use std::sync::Arc;

/// What the influences of each drawn mesh were made from, by the name of the mesh.
#[derive(Default)]
pub struct Known(HashMap<String, Arc<Modified>>);

impl Known {
    /// Tells how bones pull the meshes that changed, and forgets those that are gone.
    ///
    /// # Arguments
    ///
    /// * `modified` - every mesh that the user can edit
    /// * `assets` - gets the influences
    pub fn follow(&mut self, modified: &ModifiedMeshes, assets: &mut Assets) {
        let mut before = std::mem::take(&mut self.0);
        for modified in modified.0.values() {
            for name in modified.sources.keys() {
                let old = before.remove(name);
                let is_same = |old: &Arc<Modified>| Arc::ptr_eq(old, modified);
                let is_done = old.as_ref().or(self.0.get(name)).is_some_and(is_same);
                if !is_done {
                    replace(name, modified, assets);
                }
                self.0.insert(name.clone(), modified.clone());
            }
        }
        for name in before.keys() {
            assets.remove::<Influences>(name);
        }
    }
}

/// Makes the influences of a mesh again, or removes them if nothing pulls it anymore.
///
/// # Arguments
///
/// * `name` - the asset of the drawn mesh
/// * `modified` - what it was made from
/// * `assets` - gets the influences
fn replace(name: &str, modified: &Modified, assets: &mut Assets) {
    let weights = modified.mesh.weights();
    let vertices = modified.sources[name].iter();
    let influences = vertices.map(|vertex| influence(weights, *vertex)).collect();
    let mesh = assets
        .get::<Mesh>(name)
        .filter(|_| !weights.groups().is_empty());
    let influences = mesh
        .and_then(|mesh| Influences::of_names(mesh, influences, weights.groups().to_vec()).ok());
    match influences {
        Some(influences) => assets.insert(name, influences),
        None => _ = assets.remove::<Influences>(name),
    }
}

/// The bones that pull a vertex.
///
/// # Arguments
///
/// * `weights` - those of the mesh
/// * `vertex` - its position in the mesh
fn influence(weights: &Weights, vertex: u32) -> Influence {
    let weights = weights.of(vertex).iter();
    Influence::new(weights.map(|weight| (weight.group, weight.value)))
}
