//! What the user does to the objects without leaving the workspace.

use crate::add_mesh::add_by_key;
use crate::keys::{self, is_pressed};
use crate::lists::Asked;
use crate::menus::{self as lists, Line, menus_at_pointer, shortcuts};
use crate::mesh_actions::CopyMeshes;
use crate::object_drag::{Kind, ObjectDrag};
use crate::state::Modeling;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::Icon;
use engine_api::Extensions;
use modeling_editor_types::{WorkOn, menus};
use scene_editor_types::{DeleteObjects, DuplicateObjects, ToolContext, ToolKey};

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

/// Adds and changes objects, from the lists, the keys or a menu. The view selects them by
/// itself.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
/// * `asked` - What the user clicked in a list.
pub fn change_objects(
    ui: &mut Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    is_over: bool,
    asked: Option<Asked>,
) {
    add_by_key(ui, ctx, None, is_over);
    let mut lines = Line::all(Vec::new(), ctx.extensions, WorkOn::Objects);
    lines.retain(|line| !line.is_in(&menus::ADD));
    let (chosen, asked) = match asked {
        Some(Asked::Line(line)) => (Some(line), None),
        Some(Asked::Object(action, label)) => (None, Some((action, label))),
        None => (None, None),
    };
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
    if let Some(Line::Action(action)) = chosen {
        ctx.commands.request(action.request);
    }
    let by_key = OBJECT_ENTRIES.iter();
    let mut by_key = by_key.filter(|entry| is_over && is_pressed(ui, entry.shortcuts));
    let by_key = by_key.next().map(|entry| (entry.action, entry.label));
    if let Some((action, label)) = asked.or(by_key) {
        keys::leave_controls(ui);
        run_on_objects(ui, ctx, state, action, label);
    }
}

/// Every key that [`change_objects`] reads, with what each one does.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
pub fn keys_of(extensions: &Extensions) -> Vec<ToolKey> {
    let mut lines = Line::all(Vec::new(), extensions, WorkOn::Objects);
    lines.retain(|line| !line.is_in(&menus::ADD));
    let own = OBJECT_ENTRIES.iter().flat_map(|entry| {
        let shortcuts = entry.shortcuts.iter();
        shortcuts.map(|it| ToolKey {
            shortcut: *it,
            label: entry.label,
        })
    });
    own.chain(lists::keys_of(&lines)).collect()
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
