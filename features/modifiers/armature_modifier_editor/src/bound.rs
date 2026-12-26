use bevy_reflect::Reflect;
use editor_api::ActionError;
use editor_api::ui_kit::tr;
use engine_api::ecs::{Component, Entity};
use glam::{Affine3A, Vec3};
use modeling_editor_types::{BindTarget, BoundModifier};
use skeleton_editor_types::SceneLinks;
use skeleton_types::{Links, all_below, bone_ends, whole_skeleton};

/// The settings that tell what the modifier follows.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modifier.armature")]
pub struct BoundArmature {
    pub skeleton: Option<Entity>,
    pub bones: Vec<BoundBone>,
}

/// A bone as it is when the mesh is bound.
#[derive(Reflect, Clone, Debug, Default)]
pub struct BoundBone {
    pub name: String,
    pub bone: Entity,
    pub rest: Affine3A,
    pub ends: Vec<Vec3>,
}

impl BoundModifier for BoundArmature {
    const TARGET: &'static str = "skeleton";
    const REST: &'static str = "bones";

    fn target(&self) -> Option<Entity> {
        self.skeleton
    }

    fn bind(&mut self, target: &BindTarget) -> Result<(), ActionError> {
        let links = SceneLinks(target.world);
        let bones = match links.is_bone(target.entity) {
            true => whole_skeleton(&links, target.entity),
            false => all_below(&links, target.entity),
        };
        let place = |bone| Some(target.place(bone).ok()?.translation.into());
        let bones = bones.into_iter().map(|bone| {
            Ok(BoundBone {
                name: links.bone(bone, str::to_owned).unwrap_or_default(),
                bone,
                rest: target.place(bone)?,
                ends: bone_ends(&links, place, bone),
            })
        });
        self.bones = bones.collect::<Result<_, ActionError>>()?;
        match self.bones.is_empty() {
            true => Err(ActionError::new(tr("There is no bone in this object"))),
            false => Ok(()),
        }
    }

    fn release(&mut self) {
        self.bones.clear();
    }

    fn move_rest(&mut self, by: Affine3A) {
        for bone in &mut self.bones {
            bone.rest = by * bone.rest;
            let ends = bone.ends.iter_mut();
            ends.for_each(|end| *end = by.transform_point3(*end));
        }
    }
}
