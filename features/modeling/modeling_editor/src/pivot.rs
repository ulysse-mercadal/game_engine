//! The choice of the point and of the axes that things turn and grow around.

use bevy_reflect::Reflect;
use editor_api::egui::Ui;
use editor_api::ui_kit::{ChoiceMark, Drawing, ToolPicker, picture_choice, tr, turned, view};
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, ToolbarPart};
use engine_api::ecs::Component;
use modeling_editor_types::{MODELING, Pivot};
use scene_editor_types::ToolSettings;

/// The names of the points, in the code and for the user.
const POINTS: [(&str, &str); 4] = [
    ("Middle", "Middle"),
    ("Box", "Center of the box"),
    ("Cursor", "3D cursor"),
    ("Active", "Last selected"),
];
/// What each point does, for the user.
const HELPS: [&str; 4] = [
    "The middle of what is selected",
    "The center of the box around it",
    "Turns around the 3D cursor",
    "Turns around the last thing that you clicked",
];
/// The names of the axes, with what they do.
const AXES: [(&str, &str); 2] = [
    ("World", "Follows the scene: the axes never move"),
    ("Local", "Follows the object: the arrows turn with it"),
];

/// Chooses the point that things turn and grow around in the modeling workspace, and the axes that the
/// handles and the keys X, Y and Z follow. This is not undone.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modeling.pivot")]
pub struct ChoosePivot {
    /// The point, or none to keep it.
    pub point: Option<Pivot>,
    /// Whether the axes are those of the object instead of those of the world, or none to keep them.
    pub is_local: Option<bool>,
}

impl Action for ChoosePivot {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        if let Some(point) = self.point {
            ctx.session.insert(point);
        }
        let settings = ctx.session.get_or_default::<ToolSettings>();
        settings.is_local = self.is_local.unwrap_or(settings.is_local);
        Ok(())
    }
}

/// How to show the action that chooses the pivot.
pub fn action() -> ActionLook<ChoosePivot> {
    ActionLook::new("Pivot point")
        .field(FieldLook::new("point", "Pivot point").variants(&POINTS))
        .field(FieldLook::new("is_local", "Local"))
}

pub struct PivotChoice;

impl ToolbarPart for PivotChoice {
    fn order(&self) -> i32 {
        47
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let current = usize::from(ctx.session.get_or_default::<ToolSettings>().is_local);
        let mut chosen = ChoosePivot::default();
        let axes = ToolPicker {
            icon: None,
            name: tr("Axes"),
            value: tr(AXES[current].0),
            is_on: false,
            title: tr("Direction of the arrows"),
            keys: "",
        };
        axes.show(ui, |ui| {
            for (index, (name, help)) in AXES.into_iter().enumerate() {
                let is_on = index == current;
                let picture = |drawing: &Drawing| axes_picture(drawing, index == 1);
                let line = picture_choice(ui, tr(name), tr(help), is_on, ChoiceMark::Only, picture);
                if line.clicked() {
                    chosen.is_local = Some(index == 1);
                    ui.close();
                }
            }
        });
        let current = *ctx.session.get_or_default::<Pivot>();
        let point = ToolPicker {
            icon: None,
            name: tr("Pivot"),
            value: tr(POINTS[current as usize].1),
            is_on: false,
            title: tr("Point to turn around"),
            keys: "",
        };
        point.show(ui, |ui| {
            for (index, pivot) in Pivot::ALL.into_iter().enumerate() {
                let (name, help) = (tr(POINTS[index].1), tr(HELPS[index]));
                let is_on = pivot == current;
                let picture = |drawing: &Drawing| pivot_picture(drawing, pivot);
                if picture_choice(ui, name, help, is_on, ChoiceMark::Only, picture).clicked() {
                    chosen.point = Some(pivot);
                    ui.close();
                }
            }
        });
        if chosen.point.is_some() || chosen.is_local.is_some() {
            ctx.commands.act(&chosen);
        }
    }
}

/// How the square of the pictures is turned.
const TURN: f32 = -0.42;

/// Shows a turned object with the arrows that it gets.
///
/// # Arguments
///
/// * `drawing` - The picture.
/// * `is_local` - Whether the arrows turn with the object.
fn axes_picture(drawing: &Drawing, is_local: bool) {
    const CENTER: [f32; 2] = [20.0, 25.0];
    const LENGTH: f32 = 15.0;
    drawing.square(CENTER, 18.0, TURN, false);
    let turn = if is_local { TURN } else { 0.0 };
    let colors = view::AXES;
    let ends = [([LENGTH, 0.0], colors[0]), ([0.0, -LENGTH], colors[1])];
    for (end, color) in ends {
        drawing.arrow(CENTER, turned(end, turn, CENTER), color);
    }
}

/// Shows two objects, with the point that they turn around.
///
/// # Arguments
///
/// * `drawing` - The picture.
/// * `pivot` - The point.
fn pivot_picture(drawing: &Drawing, pivot: Pivot) {
    const FIRST: [f32; 2] = [13.0, 28.0];
    const LAST: [f32; 2] = [31.0, 17.0];
    const MIDDLE: [f32; 2] = [22.0, 22.5];
    const CURSOR: [f32; 2] = [35.0, 36.0];
    if pivot == Pivot::Box {
        let around = [
            [5.0, 9.0],
            [39.0, 9.0],
            [39.0, 36.0],
            [5.0, 36.0],
            [5.0, 9.0],
        ];
        drawing.dashes(&around, drawing.theme.secondary);
    }
    drawing.square(FIRST, 12.0, -0.3, true);
    drawing.square(LAST, 12.0, 0.25, true);
    let place = match pivot {
        Pivot::Middle | Pivot::Box => MIDDLE,
        Pivot::Active => LAST,
        Pivot::Cursor => CURSOR,
    };
    drawing.dot(place, 3.4, Drawing::MOTION);
}
