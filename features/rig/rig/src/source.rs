use edit_mesh_types::{Weight, Weights};
use engine_api::Assets;
use engine_api::ecs::{Entity, World};
use modeling_types::WeightSource;
use skeleton_types::{Binding, Influences, Skeleton, Skin};

/// Gives the bones of a file to the meshes that become editable.
pub struct BoneWeights;

impl WeightSource for BoneWeights {
    fn weights(&self, world: &World, object: Entity, mesh: &str) -> Option<Weights> {
        let skin = world.get::<Skin>(object)?;
        let binding = world.get::<Binding>(object);
        let assets = world.resource::<Assets>()?;
        let influences = assets.get::<Influences>(mesh)?;
        let skeleton = Skeleton::of(&assets, &skin, binding.as_deref(), influences)?;
        let names = skeleton.bones.into_iter().map(|bone| bone.name);
        let vertices = influences.all().iter().map(|influence| {
            let pulls = influence.pulls();
            pulls
                .map(|(group, value)| Weight { group, value })
                .collect()
        });
        Weights::new(names.collect(), vertices.collect()).ok()
    }
}
