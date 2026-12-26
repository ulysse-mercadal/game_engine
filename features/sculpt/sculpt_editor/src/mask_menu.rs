use crate::WORKSPACE;
use crate::brush_panel::missing_field;
use crate::change_mask::ChangeMask;
use crate::target::Target;
use editor_api::egui::{ScrollArea, Ui, Vec2};
use editor_api::ui_kit::{Block, Button, Entry, Fold, Icon, menu, tr};
use editor_api::{Panel, PanelContext};
use scene_editor_types::{ViewButton, action_list};
use sculpt_editor_types::{MaskChange, MaskGroup, mask_changes};

/// The changes of the mask, over the view.
pub struct MaskButton;

impl ViewButton for MaskButton {
    fn order(&self) -> i32 {
        20
    }

    fn workspace(&self) -> Option<&str> {
        Some(WORKSPACE)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let changes = mask_changes(ctx.extensions);
        menu(&action_list(ui, tr("Mask")), |ui| {
            for (index, group) in changes.chunk_by(|a, b| a.group == b.group).enumerate() {
                if index > 0 {
                    Entry::separator(ui);
                }
                for change in group {
                    entry(ui, ctx, change);
                }
            }
        });
    }
}

/// The same changes, beside the view.
pub struct MaskPanel;

impl Panel for MaskPanel {
    fn title(&self) -> &str {
        "Mask"
    }

    fn icon(&self) -> Icon {
        Icon::Mask
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        if let Err(missing) = Target::find(ctx.world, ctx.selection.main()) {
            missing_field(ui, ctx, missing);
        }
        let changes = mask_changes(ctx.extensions).into_iter();
        let is_new = |change: &MaskChange| change.group > MaskGroup::Mask;
        let (new, own): (Vec<_>, Vec<_>) = changes.partition(is_new);
        ScrollArea::vertical().show(ui, |ui| {
            let id = ui.scope_id();
            Block::new(id.with("mask"), Icon::Mask, tr("Mask")).show(ui, |ui| {
                buttons(ui, ctx, &own);
                let fold = Fold::new(id.with("new"), tr("Make it from"));
                fold.show(ui, |ui| buttons(ui, ctx, &new));
            });
        });
    }
}

/// A line of the menu for a change.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `ctx` - Runs the change.
/// * `change` - The change.
fn entry(ui: &mut Ui, ctx: &mut PanelContext, change: &MaskChange) {
    let shortcut = change.shortcut;
    let shortcut = shortcut.map(|shortcut| ui.ctx().format_shortcut(&shortcut));
    let entry = Entry::new(tr(change.label)).shortcut(shortcut.unwrap_or_default());
    if entry.show(ui).clicked() {
        run(ui, ctx, change);
    }
}

/// A button for each change, two by two.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `ctx` - Runs the changes.
/// * `changes` - The changes.
fn buttons(ui: &mut Ui, ctx: &mut PanelContext, changes: &[MaskChange]) {
    const GAP: f32 = 6.0;
    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
    for changes in changes.chunks(2) {
        ui.columns(2, |columns| {
            for (ui, change) in columns.iter_mut().zip(changes) {
                if Button::new(tr(change.label)).wide().show(ui).clicked() {
                    run(ui, ctx, change);
                }
            }
        });
    }
}

/// Changes the mask. What is at random is not the same each time.
///
/// # Arguments
///
/// * `ui` - Where the user clicked.
/// * `ctx` - Runs the change.
/// * `change` - The change.
fn run(ui: &Ui, ctx: &mut PanelContext, change: &MaskChange) {
    ctx.commands.act_late(&ChangeMask {
        seed: ui.ctx().cumulative_frame_nr() as u32,
        ..ChangeMask::new(change)
    });
}
