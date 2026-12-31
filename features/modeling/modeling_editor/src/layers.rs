//! The list that puts the selected objects in a layer.

use editor_api::egui::{Id, Popup, Sense, Ui, vec2};
use editor_api::ui_kit::{Entry, Icon, Written, size, tr, window_at_pointer, write_over};
use scene_editor_types::{ChangeLayer, ToolContext, layer_label, layer_names, layer_of};

/// The id of the list.
fn list() -> Id {
    Id::unique("modeling layers")
}

/// Whether the user writes the name of a new layer in the list.
fn is_writing() -> Id {
    list().with("writes")
}

/// Opens the list at the next frame, under the mouse.
///
/// # Arguments
///
/// * `ui` - The view.
pub fn open(ui: &Ui) {
    ui.data_mut(|data| {
        data.insert_temp(list(), true);
        data.remove::<bool>(is_writing());
    });
}

/// Shows the list while it is open. To call at each frame.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the list can read and change.
pub fn show(ui: &Ui, ctx: &mut ToolContext) {
    let opens = ui.data_mut(|data| data.remove_temp::<bool>(list()).unwrap_or(false));
    if !opens && !Popup::is_id_open(ui.ctx(), list()) {
        return;
    }
    let mut chosen = None;
    window_at_pointer(ui, list(), opens, |ui| {
        chosen = lines(ui, ctx);
        if chosen.is_some() {
            ui.close();
        }
    });
    if let Some(layer) = chosen {
        ctx.commands.act(&ChangeLayer {
            objects: ctx.selection.entities().to_vec(),
            layer: Some(layer),
        });
    }
}

/// Shows the layers, and a line to write the name of a new one. Returns the one that the user chooses.
///
/// # Arguments
///
/// * `ui` - The list.
/// * `ctx` - What the list can read.
fn lines(ui: &mut Ui, ctx: &ToolContext) -> Option<String> {
    const WIDTH: f32 = 180.0;
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing.y = 0.0;
    let objects = ctx.selection.entities().iter();
    let current: Vec<_> = objects.map(|it| layer_of(ctx.world, *it)).collect();
    let mut chosen = None;
    for name in layer_names(ctx.world) {
        let is_current = current.iter().all(|layer| *layer == name);
        let entry = Entry::new(layer_label(&name)).icon(Icon::Layer);
        if entry.checked(is_current).show(ui).clicked() {
            chosen = Some(name);
        }
    }
    Entry::separator(ui);
    if !ui.data(|data| data.get_temp(is_writing())).unwrap_or(false) {
        if Entry::new(tr("New layer…"))
            .icon(Icon::Add)
            .show(ui)
            .clicked()
        {
            ui.data_mut(|data| data.insert_temp(is_writing(), true));
        }
        return chosen;
    }
    let space = vec2(ui.available_width(), size::FIELD);
    let (area, _) = ui.allocate_exact_size(space, Sense::hover());
    match write_over(ui, list().with("name"), area, "") {
        Written::NotYet => chosen,
        Written::Done(name) if !name.trim().is_empty() => Some(name.trim().to_owned()),
        _ => {
            ui.data_mut(|data| data.remove::<bool>(is_writing()));
            chosen
        }
    }
}
