use crate::WORKSPACE;
use crate::brush_panel::missing_field;
use crate::change::ChangeSculpture;
use crate::sculptor::Sculptor;
use crate::target::Target;
use editor_api::egui::{ScrollArea, Ui, Vec2};
use editor_api::ui_kit::{Block, Button, Entry, Fold, Icon, menu, tr};
use editor_api::{Panel, PanelContext};
use scene_editor_types::{ViewButton, action_list};
use sculpt_editor_types::{CommandKind, SculptCommand, sculpt_commands};

/// The menus of what changes a whole sculpture, over the view.
pub struct CommandMenus;

impl ViewButton for CommandMenus {
    fn order(&self) -> i32 {
        20
    }

    fn workspace(&self) -> Option<&str> {
        Some(WORKSPACE)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let all = sculpt_commands(ctx.extensions);
        for commands in all.chunk_by(|a, b| a.menu.id == b.menu.id) {
            let shown = commands[0].menu;
            menu(&action_list(ui, tr(shown.label)), |ui| {
                entries(ui, ctx, commands);
            });
        }
    }
}

/// The same commands, beside the view.
pub struct CommandPanel;

impl Panel for CommandPanel {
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
        let all = sculpt_commands(ctx.extensions);
        ScrollArea::vertical().show(ui, |ui| {
            for commands in all.chunk_by(|a, b| a.menu.id == b.menu.id) {
                let shown = commands[0].menu;
                let id = ui.scope_id().with(shown.id);
                let is_new = |command: &&SculptCommand| command.kind >= CommandKind::New;
                let start = commands.iter().take_while(|it| !is_new(it)).count();
                let (now, new) = commands.split_at(start);
                Block::new(id, shown.icon, tr(shown.label)).show(ui, |ui| {
                    buttons(ui, ctx, now);
                    if !new.is_empty() {
                        let fold = Fold::new(id.with("new"), tr("Make it from"));
                        fold.show(ui, |ui| buttons(ui, ctx, new));
                    }
                });
            }
        });
    }
}

/// The lines of a menu, with a line between those of two kinds.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `ctx` - Runs the commands.
/// * `commands` - The commands.
fn entries(ui: &mut Ui, ctx: &mut PanelContext, commands: &[SculptCommand]) {
    for (index, commands) in commands.chunk_by(|a, b| a.kind == b.kind).enumerate() {
        if index > 0 {
            Entry::separator(ui);
        }
        for command in commands {
            entry(ui, ctx, command);
        }
    }
}

/// A line of the menu for a command.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `ctx` - Runs the command.
/// * `command` - The command.
fn entry(ui: &mut Ui, ctx: &mut PanelContext, command: &SculptCommand) {
    let shortcut = command.shortcut;
    let shortcut = shortcut.map(|shortcut| ui.ctx().format_shortcut(&shortcut));
    let entry = Entry::new(tr(command.label)).shortcut(shortcut.unwrap_or_default());
    if entry.show(ui).clicked() {
        run(ui, ctx, command);
    }
}

/// A button for each command, two by two.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `ctx` - Runs the commands.
/// * `commands` - The commands.
fn buttons(ui: &mut Ui, ctx: &mut PanelContext, commands: &[SculptCommand]) {
    const GAP: f32 = 6.0;
    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
    for commands in commands.chunks(2) {
        ui.columns(2, |columns| {
            for (ui, command) in columns.iter_mut().zip(commands) {
                if Button::new(tr(command.label)).wide().show(ui).clicked() {
                    run(ui, ctx, command);
                }
            }
        });
    }
}

/// Does a command. What is at random is not the same each time.
///
/// # Arguments
///
/// * `ui` - Where the user clicked.
/// * `ctx` - Runs the command.
/// * `command` - The command.
fn run(ui: &Ui, ctx: &mut PanelContext, command: &SculptCommand) {
    let sculptor = ctx.session.get::<Sculptor>();
    let object = ctx.selection.main();
    let face = object.and_then(|object| sculptor?.pointed(object));
    ctx.commands.act_late(&ChangeSculpture {
        seed: ui.ctx().cumulative_frame_nr() as u32,
        ..ChangeSculpture::new(command, face)
    });
}
