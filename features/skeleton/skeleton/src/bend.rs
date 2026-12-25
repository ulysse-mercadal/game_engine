//! Finds the meshes to bend, and the moves of their bones.

use crate::gpu::{Bender, Shape, Source};
use engine_api::Assets;
use engine_api::ecs::{Entity, Resource, World};
use glam::Affine3A;
use render_api::{ExtractContext, RenderError};
use scene_render_types::{DeformedMeshes, MeshDeformer};
use scene_types::{GlobalTransform, Mesh, MeshInstance};
use skeleton_types::{Influences, Skeleton, Skin, find_around};
use std::collections::HashMap;
use std::sync::Arc;

pub struct BendMeshes;

/// What stays from one frame to the next.
#[derive(Resource, Default)]
#[resource(id = "skeleton.bent")]
struct Bent {
    /// `None` until something bends, or if the card cannot do it.
    bender: Option<Bender>,
    /// By revision of the mesh and of the influences, and number of bones.
    sources: HashMap<([u64; 2], usize), Arc<Source>>,
    shapes: HashMap<Entity, Shape>,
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
        let skins = world.query::<(Entity, &Skin, &MeshInstance, &GlobalTransform)>();
        for (entity, skin, instance, place) in skins.iter() {
            let Some(content) = Content::find(&assets, skin, instance) else {
                continue;
            };
            let Some(moves) = moves(world, entity, content.skeleton, place) else {
                continue;
            };
            if new.bender.is_none() {
                new.bender = Bender::new(ctx.device);
            }
            let Some(bender) = &new.bender else {
                break;
            };
            let key = (content.revisions, content.skeleton.bones.len());
            let known = new.sources.get(&key).cloned();
            let known = known.or_else(|| sources.remove(&key));
            let Some(source) = known.or_else(|| bender.send(ctx, &content).map(Arc::new)) else {
                continue;
            };
            new.sources.insert(key, source.clone());
            let shape = shapes.remove(&entity).filter(|it| it.fits(&source, &moves));
            let mut shape = shape.unwrap_or_else(|| bender.shape(ctx.device, source, &moves));
            bender.bend(ctx.queue, &mut encoder, &mut shape, &moves);
            new.shapes.insert(entity, shape);
        }
        ctx.queue.submit([encoder.finish()]);
        let meshes = new.shapes.iter();
        let meshes = meshes.map(|(entity, shape)| (*entity, shape.deformed()));
        let meshes = meshes.collect();
        ctx.inputs.insert(new);
        Ok(meshes)
    }
}

/// The assets that a skin needs.
pub struct Content<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    pub influences: &'a Influences,
    pub skeleton: &'a Skeleton,
    /// Of the mesh and of the influences.
    pub revisions: [u64; 2],
}

impl<'a> Content<'a> {
    fn find(assets: &'a Assets, skin: &Skin, instance: &'a MeshInstance) -> Option<Self> {
        let name = &instance.mesh;
        let (mesh, mesh_revision) = assets.get_with_revision::<Mesh>(name)?;
        let (influences, revision) = assets.get_with_revision::<Influences>(name)?;
        let skeleton = assets.get::<Skeleton>(&skin.skeleton)?;
        // An empty buffer cannot be bound.
        let is_empty = skeleton.bones.is_empty() || mesh.indices().is_empty();
        (!is_empty && influences.fits(mesh)).then_some(Self {
            name,
            mesh,
            influences,
            skeleton,
            revisions: [mesh_revision, revision],
        })
    }
}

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
