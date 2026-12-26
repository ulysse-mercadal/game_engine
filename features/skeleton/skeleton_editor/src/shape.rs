//! Lets the mouse find meshes where their bones put them.

use editor_api::WorldView;
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::{Affine3A, Vec3};
use scene_editor_types::MeshShape;
use scene_types::{GlobalTransform, Mesh};
use skeleton_editor_types::SceneLinks;
use skeleton_types::{Binding, Influences, Skeleton, Skin, find_around};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

/// Remembers the boxes of each mesh, since the mouse asks for them each time that it moves.
#[derive(Default)]
pub struct BentShapes(Mutex<HashMap<Key, Arc<Boxes>>>);

/// Revisions of the mesh and of what pulls it, and number of bones.
type Key = (u64, u64, usize);
/// See [`Influences::boxes`].
type Boxes = Vec<Option<[Vec3; 2]>>;

/// Past this many, those that are not used anymore are likely the most of them.
const MOST_KNOWN: usize = 256;

impl BentShapes {
    /// The boxes around what each bone moves. They are kept until the mesh, or what pulls
    /// it, changes. All of them are forgotten when there are too many.
    ///
    /// # Arguments
    ///
    /// * `key` - The revisions of the mesh and of what pulls it, and the number of bones.
    /// * `mesh` - The mesh.
    /// * `influences` - How much each bone moves each vertex.
    fn boxes(&self, key: Key, mesh: &Mesh, influences: &Influences) -> Arc<Boxes> {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if known.len() > MOST_KNOWN {
            known.clear();
        }
        let boxes = known.entry(key);
        let boxes = boxes.or_insert_with(|| Arc::new(influences.boxes(mesh, key.2)));
        boxes.clone()
    }
}

impl MeshShape for BentShapes {
    fn bounds(
        &self,
        world: WorldView,
        entity: Entity,
        name: &str,
        mesh: &Mesh,
    ) -> Option<[Vec3; 2]> {
        with_moves(world, entity, name, mesh, |influences, moves, revisions| {
            let key = (revisions[0], revisions[1], moves.len());
            let boxes = self.boxes(key, mesh, influences);
            Influences::bounds(&boxes, moves)
        })
    }

    fn shape(&self, world: WorldView, entity: Entity, name: &str, mesh: &Mesh) -> Option<Mesh> {
        with_moves(world, entity, name, mesh, |influences, moves, _| {
            influences.bend(mesh, moves)
        })
    }

    fn pose(&self, world: WorldView, entity: Entity, name: &str, mesh: &Mesh) -> Option<u64> {
        with_moves(world, entity, name, mesh, |_, moves, revisions| {
            let mut hasher = DefaultHasher::new();
            revisions.hash(&mut hasher);
            for number in moves.iter().flat_map(Affine3A::to_cols_array) {
                number.to_bits().hash(&mut hasher);
            }
            Some(hasher.finish())
        })
    }
}

/// Calls `use_them` with what bends an object, if something does.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The object.
/// * `name` - The name of its mesh.
/// * `mesh` - The mesh.
/// * `use_them` - Gets how much each bone moves each vertex, how the bones moved, then the
///   revision of the mesh and the one of the influences.
fn with_moves<R>(
    world: WorldView,
    entity: Entity,
    name: &str,
    mesh: &Mesh,
    use_them: impl FnOnce(&Influences, &[Affine3A], [u64; 2]) -> Option<R>,
) -> Option<R> {
    let skin = world.get::<Skin>(entity)?;
    let place = world.get::<GlobalTransform>(entity)?;
    let assets = world.resource::<Assets>()?;
    let (_, mesh_revision) = assets.get_with_revision::<Mesh>(name)?;
    let (influences, revision) = assets.get_with_revision::<Influences>(name)?;
    let binding = world.get::<Binding>(entity);
    let skeleton = Skeleton::of(&assets, &skin, binding.as_deref(), influences)?;
    let names = skeleton.bones.iter().map(|bone| bone.name.as_str());
    let bones = find_around(&SceneLinks(world), entity, names).into_iter();
    let places = bones.map(|bone| Some(world.get::<GlobalTransform>(bone?)?.affine));
    let moves = skeleton.moves(&place.affine, places)?;
    let is_bent = influences.fits(mesh);
    is_bent
        .then(|| use_them(influences, &moves, [mesh_revision, revision]))
        .flatten()
}
