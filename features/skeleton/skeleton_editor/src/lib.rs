//! How the editor shows bones and clips.

mod bones;
mod preview;
mod shape;

use editor_api::ui_kit::{Icon, Language, tr};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, Previewers, WorldView,
    export_editor_plugin,
};
use engine_api::ecs::{ChildOf, Entity, Value};
use engine_api::{Assets, Manifest};
use scene_editor_types::{MeshShapes, ViewMarks};
use skeleton_types::{Bone, Clip, Links, Skeleton};
use std::collections::BTreeSet;

#[derive(Default)]
struct SkeletonEditor;

export_editor_plugin!(SkeletonEditor);

impl EditorPlugin for SkeletonEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("skeleton_editor", env!("CARGO_PKG_VERSION")).depends_on("skeleton")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.provide::<ViewMarks>(Box::new(bones::BoneMarks));
        registrar.provide::<MeshShapes>(Box::new(shape::BentShapes::default()));
        registrar.provide::<Previewers>(Box::new(preview::ClipPreviews));
        for id in ["scene.previewed", "skeleton.binding", "skeleton.rest"] {
            registrar.component(ComponentLook::hidden(id));
        }
        let name = FieldLook::new("name", "Name in the skeleton");
        registrar.component(
            ComponentLook::new("skeleton.bone", Icon::Bone)
                .named("Bone")
                .always_on()
                .field(name),
        );
        let skeleton = FieldLook::new("skeleton", "Skeleton").choices(skeletons);
        registrar.component(
            ComponentLook::new("skeleton.skin", Icon::Bone)
                .named("Link to the skeleton")
                .without_object_icon()
                .field(skeleton),
        );
        registrar.component(
            ComponentLook::new("skeleton.clip_player", Icon::Animation)
                .named("Clip player")
                .field(FieldLook::new("clip", "Clip").choices(clips))
                .field(FieldLook::new("is_playing", "Playing"))
                .field(FieldLook::new("repeats", "Repeats"))
                .field(speed())
                .field(FieldLook::new("fade", "Fade").unit("s").at_least(0.0))
                .field(layers()),
        );
    }
}

/// The speed of a clip, for a player and for its layers.
fn speed() -> FieldLook {
    FieldLook::new("speed", "Speed").unit("×").decimals(2)
}

/// The clips over the main one.
fn layers() -> FieldLook {
    let weight = FieldLook::new("weight", "Strength").limits(0.0, 1.0);
    let below = FieldLook::new("below", "Only from the bone").choices(bone_names);
    FieldLook::new("layers", "Layers")
        .field(FieldLook::new("clip", "Clip").choices(clips))
        .field(weight.decimals(2).starts_at(1.0))
        .field(speed().starts_at(1.0))
        .field(FieldLook::new("repeats", "Repeats").starts_on())
        .field(FieldLook::new("is_added", "Add to the others"))
        .field(below)
}

/// The bones of the scene, that a layer can start from.
///
/// # Arguments
///
/// * `world` - Where to look.
fn bone_names(world: WorldView, _: &Value) -> Vec<(String, String)> {
    let bones = world.query::<&Bone>();
    let names: BTreeSet<_> = bones.iter().map(|bone| bone.name.clone()).collect();
    let names = names.into_iter().map(|name| (name.clone(), name));
    let all = (String::new(), tr("Every bone").to_owned());
    std::iter::once(all).chain(names).collect()
}

/// The animations that the user can choose.
///
/// # Arguments
///
/// * `world` - The scene.
fn clips(world: WorldView, _: &Value) -> Vec<(String, String)> {
    let assets = world.resource::<Assets>();
    choices(assets.as_deref().map(Assets::names::<Clip>))
}

/// The skeletons that the user can choose.
///
/// # Arguments
///
/// * `world` - The scene.
fn skeletons(world: WorldView, _: &Value) -> Vec<(String, String)> {
    let assets = world.resource::<Assets>();
    choices(assets.as_deref().map(Assets::names::<Skeleton>))
}

/// Each name with what the user reads: the name in the file, then the file.
///
/// # Arguments
///
/// * `names` - The names of the assets, if there are any.
fn choices(names: Option<Vec<&str>>) -> Vec<(String, String)> {
    let names = names.unwrap_or_default().into_iter();
    let choices = names.map(|name| {
        let label = name.split_once('#').map(|(file, inside)| {
            let short = inside.split_once('/').map_or(inside, |(_, short)| short);
            format!("{short} ({file})")
        });
        (name.to_owned(), label.unwrap_or_else(|| name.to_owned()))
    });
    choices.collect()
}

/// To find bones from a panel.
struct View<'a>(WorldView<'a>);

impl Links for View<'_> {
    fn parent(&self, entity: Entity) -> Option<Entity> {
        self.0.get::<ChildOf>(entity).map(|link| link.0)
    }

    fn children(&self, entity: Entity) -> &[Entity] {
        self.0.sources::<ChildOf>(entity)
    }

    fn bone<R>(&self, entity: Entity, read: impl FnOnce(&str) -> R) -> Option<R> {
        self.0.get::<Bone>(entity).map(|bone| read(&bone.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_are_shown_with_their_file() {
        let names = vec!["robot.glb#animation/Walk", "robot.glb#animation#2", "mine"];
        let labels = choices(Some(names)).into_iter().map(|(_, label)| label);
        let expected = ["Walk (robot.glb)", "animation#2 (robot.glb)", "mine"];
        assert_eq!(labels.collect::<Vec<_>>(), expected);
    }
}
