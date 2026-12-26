use crate::shared::pointed;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::Icon;
use mesh_tools_types::in_parallel;
use sculpt_editor_types::{CommandChange, CommandKind, CommandMenu, SculptCommand};
use sculpt_types::{SculptEdit, SculptInput};

const MENU: CommandMenu = CommandMenu {
    id: "sculpt.visible",
    label: "Visibility",
    icon: Icon::Visible,
    order: 0,
};

/// The commands that put faces away.
pub const ALL: [SculptCommand; 7] = [
    whole("sculpt.show_all", "Show everything", |input| {
        each(input, |_, _| false)
    })
    .with(KeyboardShortcut::new(Modifiers::ALT, Key::H)),
    whole("sculpt.show_group", "Isolate the group", |input| {
        let group = pointed(input)?;
        let is_other = |face: u32| input.groups[face as usize] != group;
        let has_hidden = input.hidden.contains(&true);
        each(input, |face, _| !has_hidden && is_other(face))
    })
    .with(KeyboardShortcut::new(Modifiers::SHIFT, Key::H)),
    whole("sculpt.hide_group", "Hide the group", |input| {
        let group = pointed(input)?;
        each(input, |face, is_hidden| {
            is_hidden || input.groups[face as usize] == group
        })
    })
    .with(KeyboardShortcut::new(Modifiers::NONE, Key::H)),
    whole("sculpt.show_others", "Show the rest instead", |input| {
        each(input, |_, is_hidden| !is_hidden)
    }),
    whole("sculpt.hide_masked", "Hide what is protected", |input| {
        each(input, |face, is_hidden| {
            is_hidden || input.face_mask(face) > 0.5
        })
    }),
    adjust("sculpt.show_more", "Show more", |input| {
        spread(input, false)
    })
    .with(KeyboardShortcut::new(Modifiers::NONE, Key::PageUp)),
    adjust("sculpt.show_less", "Show less", |input| spread(input, true))
        .with(KeyboardShortcut::new(Modifiers::NONE, Key::PageDown)),
];

/// A command that chooses what is visible in all of the mesh.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn whole(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::Whole, change)
}

/// A command that moves the border of what is visible.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn adjust(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::Adjust, change)
}

/// Whether each face is put away.
///
/// # Arguments
///
/// * `input` - The mesh.
/// * `is_hidden` - Tells it for a face, from what it is now.
///
/// # Errors
///
/// Fails if that leaves nothing to see.
fn each(
    input: &SculptInput,
    is_hidden: impl Fn(u32, bool) -> bool + Sync,
) -> Result<SculptEdit, &'static str> {
    let hidden = in_parallel(input.hidden.len(), |face| {
        is_hidden(face as u32, input.hidden[face])
    });
    match hidden.contains(&false) {
        true => Ok(SculptEdit::Hidden(hidden)),
        false => Err("Nothing would be visible anymore"),
    }
}

/// Moves the border of what is visible by one face.
///
/// # Arguments
///
/// * `input` - The mesh.
/// * `hides` - Whether what is put away grows, instead of what is visible.
///
/// # Errors
///
/// Fails if that leaves nothing to see.
fn spread(input: &SculptInput, hides: bool) -> Result<SculptEdit, &'static str> {
    each(input, |face, is_hidden| {
        let mut around = input.faces_around(face);
        match around.any(|it| input.hidden[it as usize] == hides) {
            true => hides,
            false => is_hidden,
        }
    })
}
