//! How the editor shows bones and clips.

mod bones;
mod preview;
mod shape;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, Previewers, WorldView,
    export_editor_plugin,
};
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Assets, Manifest};
use scene_editor_types::{MeshShapes, ViewMarks};
use skeleton_types::{Bone, Clip, Links, Skeleton};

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
        registrar.component(ComponentLook::hidden("scene.previewed"));
        let name = FieldLook::new("name", "Name in the skeleton");
        registrar.component(
            ComponentLook::new("skeleton.bone", Icon::Bone)
                .always_on()
                .field(name),
        );
        let skeleton = FieldLook::new("skeleton", "Skeleton").choices(skeletons);
        registrar.component(ComponentLook::new("skeleton.skin", Icon::Bone).field(skeleton));
        registrar.component(
            ComponentLook::new("skeleton.clip_player", Icon::Animation)
                .field(FieldLook::new("clip", "Clip").choices(clips))
                .field(FieldLook::new("is_playing", "Playing"))
                .field(FieldLook::new("repeats", "Repeats"))
                .field(FieldLook::new("speed", "Speed").unit("×").decimals(2)),
        );
    }
}

fn clips(world: WorldView) -> Vec<(String, String)> {
    let assets = world.resource::<Assets>();
    choices(assets.as_deref().map(Assets::names::<Clip>))
}

fn skeletons(world: WorldView) -> Vec<(String, String)> {
    let assets = world.resource::<Assets>();
    choices(assets.as_deref().map(Assets::names::<Skeleton>))
}

/// The user reads the name in the file, then the file.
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

    fn bone(&self, entity: Entity) -> Option<String> {
        self.0.get::<Bone>(entity).map(|bone| bone.name.clone())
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
