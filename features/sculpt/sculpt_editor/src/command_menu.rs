use crate::WORKSPACE;
use crate::brush_panel::{missing_field, number_field};
use crate::change::ChangeSculpture;
use crate::sculptor::Sculptor;
use crate::settings::SculptSettings;
use crate::target::Target;
use editor_api::egui::{ScrollArea, Ui, Vec2};
use editor_api::ui_kit::{Block, Button, Entry, Fold, Icon, Number, menu, tr};
use editor_api::{Panel, PanelContext};
use scene_editor_types::{ViewButton, action_list};
use sculpt_editor_types::{CommandKind, SculptCommand, sculpt_commands};

/// The title of what starts a mask or groups again.
const NEW: &str = "Make it from";

/// The title of what takes a part of the mesh.
const TAKE: &str = "Take a part of it";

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
                let [now, new, take] = sections(commands);
                Block::new(id, shown.icon, tr(shown.label)).show(ui, |ui| {
                    buttons(ui, ctx, now);
                    if !new.is_empty() {
                        let fold = Fold::new(id.with("new"), tr(NEW));
                        fold.show(ui, |ui| {
                            if new.iter().any(|command| command.uses_tolerance) {
                                tolerance_field(ui, ctx);
                            }
                            buttons(ui, ctx, new);
                        });
                    }
                    if !take.is_empty() {
                        let fold = Fold::new(id.with("take"), tr(TAKE));
                        fold.show(ui, |ui| take_fields(ui, ctx, take));
                    }
                });
            }
        });
    }
}

/// How far from a color another one can be to count as the same.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `ctx` - Knows what the user chose.
fn tolerance_field(ui: &mut Ui, ctx: &mut PanelContext) {
    let settings = ctx.session.get_or_default::<SculptSettings>();
    let options = Number {
        range: 0.0..=1.0,
        speed: 0.005,
        ..Number::default()
    };
    number_field(ui, tr("Tolerance"), &mut settings.tolerance, &options);
}

/// What takes a part of the mesh, and how thick a copy is.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `ctx` - Runs the commands.
/// * `commands` - The commands.
fn take_fields(ui: &mut Ui, ctx: &mut PanelContext, commands: &[SculptCommand]) {
    let settings = ctx.session.get_or_default::<SculptSettings>();
    let options = Number {
        range: 0.0..=1000.0,
        speed: 0.01,
        unit: "m",
        ..Number::default()
    };
    number_field(ui, tr("Thickness"), &mut settings.thickness, &options);
    buttons(ui, ctx, commands);
}

/// The commands of a menu that change what is there, those that start again from something, and those that take a part of
/// the mesh.
///
/// # Arguments
///
/// * `commands` - All of them, by kind.
fn sections(commands: &[SculptCommand]) -> [&[SculptCommand]; 3] {
    let before = |kind: CommandKind| commands.partition_point(|it| it.kind < kind);
    let (others, take) = commands.split_at(before(CommandKind::Take));
    let (now, new) = others.split_at(before(CommandKind::New));
    [now, new, take]
}

/// The lines of a menu, with a line between those of two kinds. What starts again and what takes a part of the mesh is in
/// menus beside it, unless there is a single command.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `ctx` - Runs the commands.
/// * `commands` - The commands.
fn entries(ui: &mut Ui, ctx: &mut PanelContext, commands: &[SculptCommand]) {
    let [now, new, take] = sections(commands);
    chunks(ui, ctx, now);
    if !new.is_empty() || !take.is_empty() {
        Entry::separator(ui);
    }
    for (title, commands) in [(NEW, new), (TAKE, take)] {
        match commands {
            [] => {}
            [command] => entry(ui, ctx, command),
            _ => Entry::new(tr(title)).show_menu(ui, |ui| chunks(ui, ctx, commands)),
        }
    }
}

/// A line for each command, with a separator between those of two kinds.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `ctx` - Runs the commands.
/// * `commands` - The commands.
fn chunks(ui: &mut Ui, ctx: &mut PanelContext, commands: &[SculptCommand]) {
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
    let settings = ctx.session.get::<SculptSettings>();
    let settings = settings.cloned().unwrap_or_default();
    ctx.commands.act_late(&ChangeSculpture {
        thickness: settings.thickness,
        tolerance: settings.tolerance,
        seed: ui.ctx().cumulative_frame_nr() as u32,
        ..ChangeSculpture::new(command, face)
    });
}
