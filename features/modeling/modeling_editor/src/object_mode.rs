//! What the user does to the objects without leaving the workspace.

use crate::keys::is_pressed;
use crate::menus::entries;
use crate::object_drag::{Kind, ObjectDrag};
use crate::objects::{self, CopyObjects};
use crate::operations::choices;
use crate::state::Modeling;
use editor_api::egui::{Id, Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Icon, menu_at_pointer, tr};
use engine_api::DespawnAll;
use modeling_editor_types::menus;
use scene_editor_types::ToolContext;

/// What the user can do to objects without leaving the workspace.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ObjectAction {
    Follow(Kind),
    Duplicate,
    Delete,
}

pub struct ObjectEntry {
    pub label: &'static str,
    pub icon: Icon,
    pub shortcuts: &'static [KeyboardShortcut],
    pub action: ObjectAction,
}

const fn key(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::NONE, key)
}

pub const OBJECT_ENTRIES: [ObjectEntry; 5] = [
    ObjectEntry {
        label: "Move",
        icon: Icon::Move,
        shortcuts: &[key(Key::G)],
        action: ObjectAction::Follow(Kind::Move),
    },
    ObjectEntry {
        label: "Rotate",
        icon: Icon::Rotate,
        shortcuts: &[key(Key::R)],
        action: ObjectAction::Follow(Kind::Turn),
    },
    ObjectEntry {
        label: "Resize",
        icon: Icon::Scale,
        shortcuts: &[key(Key::S)],
        action: ObjectAction::Follow(Kind::Resize),
    },
    ObjectEntry {
        label: "Duplicate",
        icon: Icon::Duplicate,
        shortcuts: &[KeyboardShortcut::new(Modifiers::SHIFT, Key::D)],
        action: ObjectAction::Duplicate,
    },
    ObjectEntry {
        label: "Delete",
        icon: Icon::Delete,
        shortcuts: &[key(Key::X), key(Key::Delete)],
        action: ObjectAction::Delete,
    },
];

/// The view selects the objects by itself.
pub fn change_objects(ui: &mut Ui, ctx: &mut ToolContext, state: &mut Modeling, is_over: bool) {
    let mut chosen = state.asked.take();
    let choices = choices(ctx.world, ctx.extensions);
    let add = menus::ADD;
    let opens = is_over && is_pressed(ui, add.shortcuts);
    menu_at_pointer(ui, Id::unique("modeling add"), opens, |ui| {
        chosen = entries(ui, &choices, add.id).or(chosen.take());
    });
    if let Some(choice) = chosen {
        let added = objects::add(ctx.world, ctx.commands, &choice);
        state.last = added.or(state.last.take());
    }
    let asked = state.asked_action.take();
    let by_key = OBJECT_ENTRIES.iter();
    let mut by_key = by_key.filter(|entry| is_over && is_pressed(ui, entry.shortcuts));
    let by_key = by_key.next().map(|entry| (entry.action, entry.label));
    if let Some((action, label)) = asked.or(by_key) {
        run_on_objects(ui, ctx, state, action, label);
    }
}

/// `label` is what the user reads for it.
pub fn run_on_objects(
    ui: &Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    action: ObjectAction,
    label: &'static str,
) {
    let selected = ctx.selection.entities();
    if selected.is_empty() {
        return;
    }
    match action {
        ObjectAction::Follow(kind) => {
            let pointer = ui.input(|input| input.pointer.latest_pos());
            let pointer = pointer.unwrap_or(ctx.view.rect.center());
            state.object_drag = ObjectDrag::start(ctx, kind, label, pointer);
        }
        ObjectAction::Duplicate => {
            let copies = CopyObjects(selected.to_vec());
            ctx.commands.run(tr(label), copies);
            state.moves_copies = true;
        }
        ObjectAction::Delete => {
            let delete = DespawnAll(selected.to_vec());
            ctx.commands.run(tr(label), delete);
        }
    }
}
