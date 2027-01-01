//! The keys over the view that are not for a tool nor for a line of a menu.

use crate::keys::is_pressed;
use crate::last_operation::fold_last;
use crate::magnet::ChangeMagnet;
use crate::mesh_actions::SetMode;
use crate::pivot::{ChoosePivot, axes_lines, point_lines};
use crate::state::{Edited, Modeling};
use editor_api::ActionSettings;
use editor_api::egui::{Id, Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Entry, Icon, menu_at_pointer};
use engine_api::ResourceMap;
use modeling_editor_types::{LastOperation, Operate};
use scene_editor_types::{AskedView, Side, ToolContext, ToolKey, ToolSettings};

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    ListAxes,
    ListPivots,
    ListSides,
    SwitchMagnet,
    /// Shows the settings of what was just done, or only their title.
    FoldLast,
    /// Does the last operation again, on what is selected now.
    Repeat,
    SeeThrough,
}

/// The keys, whether they are only for a mesh, and what the user reads for them.
///
/// Some keyboards only write a point with Shift.
const KEYS: [(&[KeyboardShortcut], Does, bool, &str); 7] = [
    (
        &[key(Modifiers::NONE, Key::Comma)],
        Does::ListAxes,
        false,
        "Axes",
    ),
    (
        &[
            key(Modifiers::NONE, Key::Period),
            key(Modifiers::SHIFT, Key::Period),
        ],
        Does::ListPivots,
        false,
        "Pivot",
    ),
    (
        &[key(Modifiers::NONE, Key::Backtick)],
        Does::ListSides,
        false,
        "Look from",
    ),
    (
        &[key(Modifiers::SHIFT, Key::Tab)],
        Does::SwitchMagnet,
        false,
        "Magnet",
    ),
    (
        &[key(Modifiers::NONE, Key::F9)],
        Does::FoldLast,
        true,
        "Settings of the last operation",
    ),
    (
        &[key(Modifiers::SHIFT, Key::R)],
        Does::Repeat,
        true,
        "Do the last operation again",
    ),
    (
        &[SEE_THROUGH],
        Does::SeeThrough,
        true,
        "See through the mesh",
    ),
];

pub const SEE_THROUGH: KeyboardShortcut = key(Modifiers::ALT, Key::Z);

/// A shortcut.
///
/// # Arguments
///
/// * `modifiers` - The keys to hold.
/// * `key` - The key.
const fn key(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// Every key that [`read`] reads, with what each one does.
///
/// # Arguments
///
/// * `is_editing` - Whether the user changes a mesh.
pub fn keys_of(is_editing: bool) -> impl Iterator<Item = ToolKey> {
    let known = KEYS.into_iter().filter(move |it| is_editing || !it.2);
    known.flat_map(|(shortcuts, _, _, label)| {
        let shortcuts = shortcuts.iter();
        shortcuts.map(move |it| ToolKey {
            shortcut: *it,
            label,
        })
    })
}

/// Does what the pressed key is for, and shows the lists that they open.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the keys can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change, if they do.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
pub fn read(
    ui: &Ui,
    ctx: &mut ToolContext,
    state: &Modeling,
    edited: Option<&Edited>,
    is_over: bool,
) {
    let mut pressed = None;
    if is_over {
        let keys = keys_of(edited.is_some());
        keys.for_each(|it| ctx.commands.hold_shortcut(it.shortcut));
        let mut known = KEYS.iter().filter(|it| edited.is_some() || !it.2);
        pressed = known
            .find(|(shortcuts, ..)| is_pressed(ui, shortcuts))
            .map(|(_, does, ..)| *does);
    }
    if let Some(chosen) = lists(ui, ctx.session, pressed) {
        ctx.commands.act(&chosen);
    }
    match pressed {
        Some(Does::SwitchMagnet) => {
            let is_on = ctx.session.get_or_default::<ToolSettings>().is_snapping;
            ctx.commands.act(&ChangeMagnet {
                is_on: Some(!is_on),
                ..ChangeMagnet::default()
            });
        }
        Some(Does::FoldLast) => fold_last(ui),
        Some(Does::SeeThrough) => ctx.commands.act(&SetMode {
            sees_through: Some(!state.sees_through),
            ..SetMode::default()
        }),
        Some(Does::Repeat) => {
            let last = ctx.session.get::<LastOperation>();
            if let Some((last, edited)) = last.zip(edited) {
                ctx.commands.act(&Operate {
                    object: Some(edited.object),
                    kind: last.look.id().to_owned(),
                    settings: ActionSettings(last.settings.clone()),
                    ..Operate::default()
                });
            }
        }
        _ => {}
    }
}

/// Shows the lists that keys open, under the mouse. Returns the axes or the pivot that the user just chose.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `session` - What the lists change.
/// * `pressed` - The key that was just pressed.
fn lists(ui: &Ui, session: &mut ResourceMap, pressed: Option<Does>) -> Option<ChoosePivot> {
    let mut chosen = None;
    let opens = |does: Does| pressed == Some(does);
    let id = |name| Id::unique(("modeling list", name));
    menu_at_pointer(ui, id("axes"), opens(Does::ListAxes), |ui| {
        chosen = axes_lines(ui, session);
    });
    menu_at_pointer(ui, id("pivot"), opens(Does::ListPivots), |ui| {
        if let Some(point) = point_lines(ui, session) {
            chosen = Some(point);
        }
    });
    menu_at_pointer(ui, id("sides"), opens(Does::ListSides), |ui| {
        for side in Side::ALL {
            if Entry::new(side.label())
                .icon(Icon::Camera)
                .show(ui)
                .clicked()
            {
                session.insert(AskedView::From(side));
            }
        }
    });
    chosen
}
