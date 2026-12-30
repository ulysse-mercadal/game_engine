//! Draws notes in the view, and lets meshes follow them.

mod actions;
mod eraser;
mod follow;
mod lessons;
mod marks;
mod pen;

use actions::{DrawNote, RedrawNotes};
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ActionLook, ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook,
    export_editor_plugin,
};
use engine_api::Manifest;
use eraser::EraserTool;
use follow::FollowNotes;
use modeling_editor_types::{MenuAction, MenuActions, MeshTools, WorkOn, menus};
use pen::PenTool;
use scene_editor_types::ViewMarks;

#[derive(Default)]
struct NotesEditor;

export_editor_plugin!(NotesEditor);

impl EditorPlugin for NotesEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("notes_editor", env!("CARGO_PKG_VERSION")).depends_on("notes")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        const FOLLOW: &str = "Follow a note";
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        let color = FieldLook::new("color", "Color").kind(FieldKind::Color);
        registrar.component(
            ComponentLook::new("notes.notes", Icon::Note)
                .named("Notes")
                .field(color)
                .field(FieldLook::new("strokes", "Lines").closed()),
        );
        registrar.action(ActionLook::<DrawNote>::new("Draw a note"));
        registrar.action(ActionLook::<RedrawNotes>::new("Change the notes"));
        registrar.action(ActionLook::<FollowNotes>::new(FOLLOW));
        registrar.provide::<ViewMarks>(Box::new(marks::NoteMarks));
        for pen in PenTool::ALL {
            registrar.provide::<MeshTools>(Box::new(pen));
        }
        registrar.provide::<MeshTools>(Box::new(EraserTool));
        let line = MenuAction::new(FOLLOW, &menus::ALIGN, FollowNotes::default());
        registrar.provide::<MenuActions>(Box::new(line.only_on(WorkOn::Mesh)));
    }
}
