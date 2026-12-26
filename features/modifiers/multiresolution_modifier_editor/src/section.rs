use crate::NAME;
use crate::choose::ChooseLevels;
use crate::levelled::Levelled;
use crate::part::buttons;
use editor_api::egui::{Id, Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Icon, Number, Property, number, tr};
use editor_api::{ActionRequest, PanelContext, WorldView};
use engine_api::ecs::Entity;
use sculpt_editor_types::{SculptSection, SectionKey};

/// What a key does to the level that is sculpted.
#[derive(Clone, Copy)]
enum Step {
    Coarser,
    Finer,
    /// Goes to this level, that is added if it is not there.
    To(u32),
}

/// The keys, with what they do.
const KEYS: [(Modifiers, Key, Step); 8] = [
    (Modifiers::ALT, Key::Num1, Step::Coarser),
    (Modifiers::ALT, Key::Num2, Step::Finer),
    (Modifiers::COMMAND, Key::Num0, Step::To(0)),
    (Modifiers::COMMAND, Key::Num1, Step::To(1)),
    (Modifiers::COMMAND, Key::Num2, Step::To(2)),
    (Modifiers::COMMAND, Key::Num3, Step::To(3)),
    (Modifiers::COMMAND, Key::Num4, Step::To(4)),
    (Modifiers::COMMAND, Key::Num5, Step::To(5)),
];

/// The levels of the mesh that the user sculpts.
pub struct LevelSection;

impl SculptSection for LevelSection {
    fn label(&self) -> &'static str {
        NAME
    }

    fn icon(&self) -> Icon {
        Icon::Grid
    }

    fn order(&self) -> i32 {
        0
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext, object: Entity) {
        let Some(levels) = Levelled::read(ctx.world, object) else {
            return;
        };
        if levels.count() > 0 {
            let fields = [
                ("Sculpted level", levels.chosen.sculpted),
                ("Shown level", levels.chosen.shown),
            ];
            let edited = fields.map(|(label, level)| level_field(ui, label, level, levels.count()));
            let [sculpted, shown] = edited;
            choose(ctx, object, [shown, sculpted]);
        }
        buttons(ui, ctx, &levels);
    }

    fn keys(&self) -> Vec<SectionKey> {
        let keys = KEYS.iter().map(|(modifiers, key, step)| SectionKey {
            shortcut: KeyboardShortcut::new(*modifiers, *key),
            label: match step {
                Step::Coarser => "Sculpt the coarser level",
                Step::Finer => "Sculpt the finer level",
                Step::To(_) => "Go to a level",
            },
        });
        keys.collect()
    }

    fn press(&self, index: usize, world: WorldView, object: Entity) -> Option<ActionRequest> {
        let (_, _, step) = KEYS.get(index)?;
        let levels = Levelled::read(world, object)?;
        let now = levels.chosen.sculpted;
        let level = match step {
            Step::Coarser => now.saturating_sub(1),
            Step::Finer => (now + 1).min(levels.count()),
            Step::To(level) => *level,
        };
        let action = ChooseLevels {
            object: Some(object),
            sculpted: Some(level),
            shown: None,
        };
        (level != now).then(|| ActionRequest::new(&action, None))
    }
}

/// A level that the user can change. Returns the new one, and the gesture that changes it.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `label` - What it is, in English.
/// * `level` - The level.
/// * `count` - How many there are.
fn level_field(ui: &mut Ui, label: &str, level: u32, count: u32) -> Option<(u32, Option<Id>)> {
    let options = Number {
        decimals: 0,
        speed: 0.05,
        step: Some(1.0),
        range: 0.0..=f64::from(count),
        has_gauge: true,
        ..Number::default()
    };
    let label = tr(label);
    let field = |ui: &mut Ui| number(ui, label, f64::from(level), &options);
    let edited = Property::new(label).show(ui, field).0?;
    Some((edited.value as u32, edited.gesture)).filter(|(new, _)| *new != level)
}

/// Goes to the levels that the user just chose.
///
/// # Arguments
///
/// * `ctx` - Gets the change.
/// * `object` - The object.
/// * `edited` - The level to show and the one to sculpt, with their gestures.
fn choose(ctx: &mut PanelContext, object: Entity, edited: [Option<(u32, Option<Id>)>; 2]) {
    let gesture = edited.iter().flatten().find_map(|(_, gesture)| *gesture);
    let [shown, sculpted] = edited.map(|edited| Some(edited?.0));
    if shown.or(sculpted).is_none() {
        return;
    }
    let action = ChooseLevels {
        object: Some(object),
        shown,
        sculpted,
    };
    match gesture {
        Some(gesture) => ctx.commands.act_during(gesture, &action),
        None => ctx.commands.act(&action),
    }
}
