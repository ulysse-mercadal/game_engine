use crate::COMPONENT;
use crate::change::{ChangeLevels, LevelChange};
use crate::levelled::Levelled;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Button, Entry, Icon, menu, tr};
use editor_api::{GameState, PanelContext};
use engine_api::ecs::Entity;
use modeling_editor_types::ModifierPart;

/// What is in the menu, in groups.
const MORE: [&[LevelChange]; 3] = [
    &[LevelChange::SubdivideFlat, LevelChange::DeleteHigher],
    &[LevelChange::Unsubdivide, LevelChange::Rebuild],
    &[LevelChange::ApplyBase],
];

/// The buttons that change the levels, below the settings of the modifier.
pub struct LevelButtons;

impl ModifierPart for LevelButtons {
    fn component(&self) -> &'static str {
        COMPONENT
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext, object: Entity) {
        if let Some(levels) = Levelled::read(ctx.world, object) {
            buttons(ui, ctx, &levels);
        }
    }
}

/// The button that adds a level, and the menu with what else can be done.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `ctx` - Gets the changes.
/// * `levels` - The levels of the object.
pub fn buttons(ui: &mut Ui, ctx: &mut PanelContext, levels: &Levelled) {
    let mut asked = None;
    ui.add_enabled_ui(ctx.game == GameState::Stopped, |ui| {
        let subdivide = LevelChange::Subdivide;
        let button = Button::new(tr(subdivide.label())).icon(Icon::Add).wide();
        let is_possible = subdivide.is_possible(levels);
        let button = ui.add_enabled_ui(is_possible, |ui| button.show(ui)).inner;
        asked = button.clicked().then_some(subdivide);
        let more = Button::new(tr("Change the levels")).wide().show(ui);
        menu(&more, |ui| asked = entries(ui, levels).or(asked));
    });
    if let Some(change) = asked {
        ctx.commands.act_late(&ChangeLevels {
            object: Some(levels.object),
            change,
        });
    }
}

/// The lines of the menu. Returns the one that was clicked.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `levels` - The levels of the object.
fn entries(ui: &mut Ui, levels: &Levelled) -> Option<LevelChange> {
    let mut asked = None;
    for (index, group) in MORE.iter().enumerate() {
        if index > 0 {
            ui.separator();
        }
        for change in *group {
            let line = Entry::new(tr(change.label())).enabled(change.is_possible(levels));
            if line.show(ui).clicked() {
                asked = Some(*change);
            }
        }
    }
    asked
}
