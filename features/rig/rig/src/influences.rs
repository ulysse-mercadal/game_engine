use edit_mesh_types::Weights;
use engine_api::ecs::{Entity, SystemContext};
use engine_api::{Assets, ecs::Access};
use modeling_types::{Modified, ModifiedMeshes};
use scene_types::Mesh;
use skeleton_types::{Binding, Influence, Influences, Skeleton, SkeletonBone, Skin};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// What the influences of each drawn mesh were made from, by the name of the mesh.
#[derive(Default)]
pub struct Known(HashMap<String, Source>);

/// A mesh, and the bones that pull it.
#[derive(Clone, Default)]
struct Source {
    modified: Arc<Modified>,
    bones: BTreeSet<String>,
}

impl Source {
    /// Whether nothing changed.
    ///
    /// # Arguments
    ///
    /// * `other` - What it was.
    fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.modified, &other.modified) && self.bones == other.bones
    }
}

/// Everything that [`Known::follow`] reads and changes.
pub fn access() -> Access {
    Access::new()
        .query::<(Entity, &Skin, Option<&Binding>)>()
        .read_resource::<ModifiedMeshes>()
        .write_resource::<Assets>()
}

impl Known {
    /// Tells how bones pull the meshes that changed, and forgets those that are gone. Bones do not pull a mesh that
    /// the user sculpts, so that a vertex is drawn where it is.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the system has access to.
    pub fn follow(&mut self, ctx: &SystemContext) {
        let resources = (
            ctx.resource::<ModifiedMeshes>(),
            ctx.resource_mut::<Assets>(),
        );
        let (Some(modified), Some(mut assets)) = resources else {
            return;
        };
        let mut sources: HashMap<&str, Source> = HashMap::new();
        for (object, skin, binding) in ctx.query::<(Entity, &Skin, Option<&Binding>)>().iter() {
            let modified = modified.0.get(&object);
            let Some(modified) = modified.filter(|it| it.corners.is_empty()) else {
                continue;
            };
            let bones = bones(&assets, skin, binding);
            for name in modified.sources.keys() {
                let source = sources.entry(name).or_default();
                source.modified = modified.clone();
                source
                    .bones
                    .extend(bones.iter().map(|bone| bone.name.clone()));
            }
        }
        self.0.retain(|name, _| {
            let is_kept = sources.contains_key(name.as_str());
            if !is_kept {
                assets.remove::<Influences>(name);
            }
            is_kept
        });
        for (name, source) in sources {
            if self.0.get(name).is_none_or(|old| !source.is_same(old)) {
                replace(name, &source, &mut assets);
                self.0.insert(name.to_owned(), source);
            }
        }
    }
}

/// The bones that an object is attached to.
///
/// # Arguments
///
/// * `assets` - Where the skeletons of the files are.
/// * `skin` - The one of the object.
/// * `binding` - The one of the object, if it has one.
fn bones<'a>(assets: &'a Assets, skin: &Skin, binding: Option<&'a Binding>) -> &'a [SkeletonBone] {
    let skeleton = || assets.get::<Skeleton>(&skin.skeleton);
    let bones = binding.map(|binding| &binding.bones);
    let bones = bones.or_else(|| skeleton().map(|skeleton| &skeleton.bones));
    bones.map_or(&[], Vec::as_slice)
}

/// Makes the influences of a mesh again, or removes them if nothing pulls it anymore.
///
/// # Arguments
///
/// * `name` - The asset of the drawn mesh.
/// * `source` - What it was made from, and the bones.
/// * `assets` - Gets the influences.
fn replace(name: &str, source: &Source, assets: &mut Assets) {
    let weights = source.modified.mesh.weights();
    let names = weights.groups().iter();
    let names: Vec<_> = names
        .filter(|name| source.bones.contains(*name))
        .cloned()
        .collect();
    let has_bones = !names.is_empty();
    let weights = weights.moved_to(names, |name| Some(name.to_owned()));
    let vertices = source.modified.sources[name].iter();
    let influences = vertices
        .map(|vertex| influence(&weights, *vertex))
        .collect();
    let mesh = assets.get::<Mesh>(name).filter(|_| has_bones);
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
/// * `weights` - Those of the mesh.
/// * `vertex` - Its position in the mesh.
fn influence(weights: &Weights, vertex: u32) -> Influence {
    let weights = weights.of(vertex).iter();
    Influence::new(weights.map(|weight| (weight.group, weight.value)))
}
