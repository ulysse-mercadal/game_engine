//! What the user does to the objects without leaving the workspace.

use crate::keys::{self, is_pressed};
use crate::menus::{Line, bar, button, buttons, entries, menus_at_pointer, shortcuts};
use crate::mesh_actions::CopyMeshes;
use crate::object_drag::{Kind, ObjectDrag};
use crate::operations::choices;
use crate::state::Modeling;
use editor_api::ActionSettings;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Entry, Icon, menu, tr};
use modeling_editor_types::{AddMesh, WorkOn, menus};
use scene_editor_types::{DeleteObjects, DuplicateObjects, ToolContext};

/// What the user can do to objects without leaving the workspace.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ObjectAction {
    Follow(Kind),
    Duplicate,
    /// The copies change with the first ones.
    DuplicateLinked,
    Delete,
}

pub struct ObjectEntry {
    pub label: &'static str,
    pub icon: Icon,
    pub shortcuts: &'static [KeyboardShortcut],
    pub action: ObjectAction,
}

/// A shortcut without modifiers.
///
/// # Arguments
///
/// * `key` - The key.
const fn key(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::NONE, key)
}

pub const OBJECT_ENTRIES: [ObjectEntry; 6] = [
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
        label: "Duplicate with the same mesh",
        icon: Icon::Duplicate,
        shortcuts: &[KeyboardShortcut::new(Modifiers::ALT, Key::D)],
        action: ObjectAction::DuplicateLinked,
    },
    ObjectEntry {
        label: "Delete",
        icon: Icon::Delete,
        shortcuts: &[key(Key::X), key(Key::Delete)],
        action: ObjectAction::Delete,
    },
];

/// Adds and changes objects, from the bar, the keys or a menu. The view selects them by
/// itself.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
pub fn change_objects(ui: &mut Ui, ctx: &mut ToolContext, state: &mut Modeling, is_over: bool) {
    let mut choices = choices(ctx.world, ctx.extensions);
    let add = menus::ADD;
    choices.retain(|choice| choice.entry.menu.is_some_and(|menu| menu.id == add.id));
    let lines = Line::all(choices, ctx.extensions, WorkOn::Objects);
    let mut bar = bar(ui, ctx.view.rect);
    let all = lines.iter().cloned();
    let (of_object, others): (Vec<_>, Vec<_>) = all.partition(|line| line.is_in(&menus::OBJECT));
    let mut chosen = buttons(&mut bar, &others);
    let mut asked = None;
    if !ctx.selection.entities().is_empty() {
        menu(&button(&mut bar, menus::OBJECT.label), |ui| {
            for entry in &OBJECT_ENTRIES {
                let line = Entry::new(tr(entry.label)).icon(entry.icon);
                let line = line.shortcut(keys::name(ui, entry.shortcuts));
                if line.show(ui).clicked() {
                    asked = Some((entry.action, entry.label));
                }
            }
            chosen = entries(ui, &of_object, menus::OBJECT.id).or(chosen.take());
        });
    }
    state.bar_bottom = bar.min_rect().bottom();
    if is_over {
        shortcuts(&lines).for_each(|shortcut| ctx.commands.hold_shortcut(shortcut));
    }
    let by_key = || {
        let mut by_key = lines.iter().filter(|_| is_over);
        by_key
            .find(|line| is_pressed(ui, line.shortcuts()))
            .cloned()
    };
    let chosen = menus_at_pointer(ui, &lines, is_over)
        .or(chosen)
        .or_else(by_key);
    match chosen {
        Some(Line::Operation(choice)) => {
            let settings = choice.settings(ctx.world, None);
            ctx.commands.act(&AddMesh {
                kind: choice.look.id().to_owned(),
                settings: ActionSettings(settings.unwrap_or_default()),
                ..AddMesh::default()
            });
        }
        Some(Line::Action(action)) => ctx.commands.request(action.request),
        None => {}
    }
    let by_key = OBJECT_ENTRIES.iter();
    let mut by_key = by_key.filter(|entry| is_over && is_pressed(ui, entry.shortcuts));
    let by_key = by_key.next().map(|entry| (entry.action, entry.label));
    if let Some((action, label)) = asked.or(by_key) {
        keys::leave_controls(ui);
        run_on_objects(ui, ctx, state, action, label);
    }
}

/// Does something to the selected objects.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `action` - What to do.
/// * `label` - What the user reads for it, in English.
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
            let objects = selected.to_vec();
            ctx.commands.act(&CopyMeshes { objects });
            state.moves_copies = true;
        }
        ObjectAction::DuplicateLinked => {
            let objects = selected.to_vec();
            ctx.commands.act(&DuplicateObjects { objects });
            state.moves_copies = true;
        }
        ObjectAction::Delete => {
            let objects = selected.to_vec();
            ctx.commands.act(&DeleteObjects { objects });
        }
    }
}
