//! The workspace where objects are animated, with keys and curves.

mod actions;
mod axis;
mod canvas;
mod curve_actions;
mod curve_panel;
mod dope_sheet;
mod edit;
mod graph;
mod key_actions;
mod keyboard;
mod keying;
mod list;
mod menus;
mod record;
mod ruler;
mod session;
mod shown;
mod timeline;
mod transform;
mod transport;

use animation_types::{Curves, Playback, Timeline};
use curve_panel::CurvePanel;
use dope_sheet::DopeSheet;
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ChangeFollowers, ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, Place, Workspace,
    export_editor_plugin,
};
use engine_api::Manifest;
use engine_api::ecs::Component;
use graph::Graph;

const WORKSPACE: &str = "animation";

#[derive(Default)]
struct AnimationEditor;

export_editor_plugin!(AnimationEditor);

impl EditorPlugin for AnimationEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("animation_editor", env!("CARGO_PKG_VERSION")).depends_on("animation")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        register_looks(registrar);
        registrar.provide::<ChangeFollowers>(Box::new(record::Recorder));
        registrar.workspace_panel("animation.dope_sheet", DopeSheet::default());
        registrar.workspace_panel("animation.graph", Graph::default());
        registrar.workspace_panel("animation.curve", CurvePanel);
        registrar.workspace(
            Workspace::new(WORKSPACE, "Animation", Icon::Animation)
                .order(30)
                .panel("scene.viewport", Place::Center)
                .panel("scene.hierarchy", Place::Left)
                .panel("inspector.entity", Place::Right)
                .panel("animation.curve", Place::Right)
                .split_panel("animation.dope_sheet", Place::Bottom, 0.45)
                .panel("animation.graph", Place::Bottom),
        );
        actions::register(registrar);
    }
}

/// Adds how the components of the animation are shown.
///
/// # Arguments
///
/// * `registrar` - What gets them.
fn register_looks(registrar: &mut EditorRegistrar) {
    registrar.component(ComponentLook::hidden(Curves::ID));
    registrar.component(
        ComponentLook::new(Playback::ID, Icon::Animation)
            .named("Playback")
            .field(FieldLook::new("is_playing", "Plays"))
            .field(FieldLook::new("repeats", "Repeats"))
            .field(FieldLook::new("speed", "Speed").unit("×")),
    );
    registrar.component(
        ComponentLook::new(Timeline::ID, Icon::Animation)
            .named("Timeline")
            .field(FieldLook::new("start", "Start"))
            .field(FieldLook::new("end", "End"))
            .field(FieldLook::new("frames_per_second", "Frames per second").limits(1.0, 1000.0)),
    );
}
