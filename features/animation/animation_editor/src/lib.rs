//! The workspace where objects are animated, with keys and curves.

mod axis;
mod canvas;
mod curve_panel;
mod dope_sheet;
mod edit;
mod graph;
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
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::{Icon, Language, tr};
use editor_api::{
    Action, ActionContext, ChangeFollowers, ComponentLook, EditorPlugin, EditorRegistrar,
    FieldLook, Place, Workspace, export_editor_plugin,
};
use engine_api::Manifest;
use engine_api::ecs::Component;
use graph::Graph;
use session::Session;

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
        registrar.action(Action {
            id: "animation.insert",
            label: "Insert keys",
            icon: Some(Icon::Keyframe),
            shortcut: Some(KeyboardShortcut::new(Modifiers::NONE, Key::I)),
            workspace: None,
            is_enabled: |ctx| !ctx.selection.entities().is_empty(),
            run: insert_keys,
        });
        registrar.action(Action {
            id: "animation.play",
            label: "Play the animation",
            icon: Some(Icon::Play),
            shortcut: Some(KeyboardShortcut::new(Modifiers::NONE, Key::Space)),
            workspace: Some(WORKSPACE),
            is_enabled: |_| true,
            run: |ctx| ctx.session.get_or_default::<Session>().toggle_play(),
        });
    }
}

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

/// Keys where the selected objects are.
fn insert_keys(ctx: &mut ActionContext) {
    let wanted = canvas::placement(ctx.selection.entities());
    let mut session = ctx.session.remove::<Session>().unwrap_or_default();
    let edit = keying::insert(ctx.world, session.frame, &wanted);
    edit.run(ctx.world, ctx.commands, &mut session, tr("Insert keys"));
    ctx.session.insert(session);
}
