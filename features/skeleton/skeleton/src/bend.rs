//! Finds the meshes to bend, and the moves of their bones.

use crate::gpu::{Bender, Shape, Source};
use engine_api::Assets;
use engine_api::ecs::{Entity, Resource, World};
use glam::Affine3A;
use render_api::{ExtractContext, RenderError};
use scene_render_types::{DeformedMeshes, MeshDeformer};
use scene_types::{DrawnMeshes, GlobalTransform, Mesh, MeshInstance};
use skeleton_types::{Binding, Influences, Skeleton, Skin, find_around};
use std::collections::HashMap;
use std::sync::Arc;

pub struct BendMeshes;

/// By revision of the mesh and of the influences, and number of bones.
type Sources = HashMap<([u64; 2], usize), Arc<Source>>;

/// What stays from one frame to the next.
#[derive(Resource, Default)]
#[resource(id = "skeleton.bent")]
struct Bent {
    /// `None` until something bends, or if the card cannot do it.
    bender: Option<Bender>,
    sources: Sources,
    /// By object, and name of the mesh.
    shapes: HashMap<(Entity, String), Shape>,
}

impl Bent {
    /// The meshes that are bent, by object and by name.
    fn meshes(&self) -> DeformedMeshes {
        let mut meshes = DeformedMeshes::new();
        for ((entity, name), shape) in &self.shapes {
            let own = meshes.entry(*entity).or_default();
            own.insert(name.clone(), shape.deformed());
        }
        meshes
    }
}

impl MeshDeformer for BendMeshes {
    fn deform(&self, ctx: &mut ExtractContext) -> Result<DeformedMeshes, RenderError> {
        let old = ctx.inputs.remove::<Bent>().unwrap_or_default();
        let world = ctx.world;
        let Some(assets) = world.resource::<Assets>() else {
            return Ok(DeformedMeshes::new());
        };
        let mut new = Bent {
            bender: old.bender,
            ..Bent::default()
        };
        let (mut sources, mut shapes) = (old.sources, old.shapes);
        let mut encoder = ctx.device.create_command_encoder(&Default::default());
        let one = world.query::<(Entity, &Skin, &MeshInstance, &GlobalTransform)>();
        let several = world.query::<(Entity, &Skin, &DrawnMeshes, &GlobalTransform)>();
        let several = several.iter().flat_map(|(entity, skin, meshes, place)| {
            let meshes = meshes.0.iter();
            meshes.map(move |mesh| (entity, skin, mesh, place))
        });
        for (entity, skin, instance, place) in one.iter().chain(several) {
            let Some(content) =
                Content::find(&assets, skin, world.get(entity).as_deref(), instance)
            else {
                continue;
            };
            let Some(moves) = moves(world, entity, &content.skeleton, place) else {
                continue;
            };
            if new.bender.is_none() {
                new.bender = Bender::new(ctx.device);
            }
            let Some(bender) = &new.bender else {
                break;
            };
            let Some(source) = source_of(ctx, bender, &content, &mut new.sources, &mut sources)
            else {
                continue;
            };
            let key = (entity, instance.mesh.clone());
            let shape = shapes.remove(&key).filter(|it| it.fits(&source, &moves));
            let mut shape = shape.unwrap_or_else(|| bender.shape(ctx.device, source, &moves));
            bender.bend(ctx.queue, &mut encoder, &mut shape, &moves);
            new.shapes.insert(key, shape);
        }
        ctx.queue.submit([encoder.finish()]);
        let meshes = new.meshes();
        ctx.inputs.insert(new);
        Ok(meshes)
    }
}

/// What the card needs of a mesh to bend it, sent only once. `None` if it is too large for the
/// card, or has to wait.
///
/// # Arguments
///
/// * `ctx` - What gives the card.
/// * `bender` - What sends it.
/// * `content` - The mesh and its bones.
/// * `sources` - Those of this frame, which gets it.
/// * `old` - Those of the last frame that were not used yet.
fn source_of(
    ctx: &mut ExtractContext,
    bender: &Bender,
    content: &Content,
    sources: &mut Sources,
    old: &mut Sources,
) -> Option<Arc<Source>> {
    let key = (content.revisions, content.skeleton.bones.len());
    let known = sources.get(&key).cloned();
    let known = known.or_else(|| old.remove(&key));
    let source = known.or_else(|| bender.send(ctx, content).map(Arc::new))?;
    sources.insert(key, source.clone());
    Some(source)
}

/// The assets that a skin needs.
pub struct Content<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    pub influences: &'a Influences,
    pub skeleton: Skeleton,
    /// Of the mesh and of the influences.
    pub revisions: [u64; 2],
    /// The one of the mesh, see [`Assets::origin`].
    pub origin: u64,
}

impl<'a> Content<'a> {
    /// What bends a mesh, or `None` if something is missing.
    ///
    /// A mesh without a triangle or without a bone is left out, because an empty buffer
    /// cannot be bound.
    ///
    /// # Arguments
    ///
    /// * `assets` - Where to look.
    /// * `skin` - The one of the object.
    /// * `binding` - The one of the object, if it has one.
    /// * `instance` - The mesh.
    fn find(
        assets: &'a Assets,
        skin: &Skin,
        binding: Option<&Binding>,
        instance: &'a MeshInstance,
    ) -> Option<Self> {
        let name = &instance.mesh;
        let (mesh, mesh_revision) = assets.get_with_revision::<Mesh>(name)?;
        let origin = assets.origin::<Mesh>(name)?;
        let (influences, revision) = assets.get_with_revision::<Influences>(name)?;
        let skeleton = Skeleton::of(assets, skin, binding, influences)?;
        let is_empty = skeleton.bones.is_empty() || mesh.indices().is_empty();
        (!is_empty && influences.fits(mesh)).then_some(Self {
            name,
            mesh,
            influences,
            skeleton,
            revisions: [mesh_revision, revision],
            origin,
        })
    }
}

/// How each bone moves the vertices of a mesh. `None` if the mesh is flat, since
/// nothing can be placed in it.
///
/// # Arguments
///
/// * `world` - The world.
/// * `entity` - The entity that has the mesh.
/// * `skeleton` - The bones that pull it.
/// * `place` - Where the entity is.
fn moves(
    world: &World,
    entity: Entity,
    skeleton: &Skeleton,
    place: &GlobalTransform,
) -> Option<Vec<Affine3A>> {
    let names = skeleton.bones.iter().map(|bone| bone.name.as_str());
    let bones = find_around(world, entity, names).into_iter();
    let places = bones.map(|bone| Some(world.get::<GlobalTransform>(bone?)?.affine));
    skeleton.moves(&place.affine, places)
}
