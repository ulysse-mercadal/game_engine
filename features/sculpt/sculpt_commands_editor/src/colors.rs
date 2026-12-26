use editor_api::ui_kit::Icon;
use glam::Vec4;
use sculpt_editor_types::{CommandChange, CommandKind, CommandMenu, SculptCommand};
use sculpt_types::{MeshColors, SculptEdit, SculptInput};

const MENU: CommandMenu = CommandMenu {
    id: "sculpt.colors",
    label: "Color",
    icon: Icon::Material,
    order: 30,
};

/// The commands that change the colors where the mask leaves the surface free.
pub const ALL: [SculptCommand; 2] = [
    whole("sculpt.colors_fill", "Fill", |input| {
        cover(input, input.color)
    }),
    whole("sculpt.colors_none", "Remove the colors", |input| {
        cover(input, Vec4::ZERO)
    }),
];

/// A command that does the same to all the vertices.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn whole(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::Whole, change)
}

/// Brings the vertices to a color, as much as they are free.
///
/// # Arguments
///
/// * `input` - The mesh, with its mask.
/// * `color` - The color.
fn cover(input: &SculptInput, color: Vec4) -> Result<SculptEdit, &'static str> {
    let free = input.free(None);
    let colors = MeshColors::of(input.mesh);
    let colors = colors.changed(input.mesh, |vertex, now| {
        now.lerp(color, free[vertex as usize])
    });
    Ok(SculptEdit::Colors(colors))
}
