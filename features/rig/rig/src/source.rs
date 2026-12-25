use edit_mesh_types::{Weight, Weights};
use engine_api::Assets;
use engine_api::ecs::{Entity, World};
use modeling_types::WeightSource;
use skeleton_types::{Binding, Influences, Skeleton, Skin};

/// Gives the bones of a file to the meshes that become editable. A bone that took the place of a
/// removed one is there several times, but has a single group.
pub struct BoneWeights;

impl WeightSource for BoneWeights {
    fn weights(&self, world: &World, object: Entity, mesh: &str) -> Option<Weights> {
        let skin = world.get::<Skin>(object)?;
        let binding = world.get::<Binding>(object);
        let assets = world.resource::<Assets>()?;
        let influences = assets.get::<Influences>(mesh)?;
        let skeleton = Skeleton::of(&assets, &skin, binding.as_deref(), influences)?;
        let mut names: Vec<String> = Vec::new();
        let mut groups = Vec::new();
        for bone in skeleton.bones {
            let known = names.iter().position(|name| *name == bone.name);
            groups.push(known.unwrap_or(names.len()) as u32);
            if known.is_none() {
                names.push(bone.name);
            }
        }
        let vertices = influences.all().iter().map(|influence| {
            let mut weights: Vec<Weight> = Vec::new();
            for (bone, value) in influence.pulls() {
                let group = *groups.get(bone as usize)?;
                match weights.iter_mut().find(|weight| weight.group == group) {
                    Some(weight) => weight.value += value,
                    None => weights.push(Weight { group, value }),
                }
            }
            Some(weights)
        });
        let vertices: Option<_> = vertices.collect();
        Weights::new(names, vertices?).ok()
    }
}
