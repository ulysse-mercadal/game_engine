//! The choice of the point and of the axes that things turn and grow around.

use bevy_reflect::Reflect;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Entry, Icon, ToolPicker, tr};
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, ToolbarPart};
use engine_api::ResourceMap;
use engine_api::ecs::Component;
use modeling_editor_types::{MODELING, Pivot};
use scene_editor_types::{Axes, ToolSettings};

/// The names of the points, in the code and for the user, in the order of [`Pivot::ALL`].
const POINTS: [(&str, &str); Pivot::ALL.len()] = [
    ("Middle", "Middle"),
    ("Active", "Last selected"),
    ("Each", "Each on its own"),
    ("Cursor", "3D cursor"),
    ("Box", "Center of the box"),
];
const POINT_ICONS: [Icon; POINTS.len()] = [
    Icon::Pivot,
    Icon::Select,
    Icon::Spread,
    Icon::Cursor,
    Icon::SelectBox,
];
/// The names of the axes, in the code and for the user, in the order of [`Axes::ALL`].
const AXES: [(&str, &str); Axes::ALL.len()] = [
    ("World", "World"),
    ("Local", "Local"),
    ("Normal", "Normal"),
    ("View", "Of the view"),
    ("Cursor", "3D cursor"),
    ("Parent", "Parent"),
];
const AXES_ICONS: [Icon; AXES.len()] = [
    Icon::World,
    Icon::Cube,
    Icon::AlongNormals,
    Icon::Camera,
    Icon::Cursor,
    Icon::Link,
];

/// Chooses the point that things turn and grow around in the modeling workspace, and the axes that the
/// handles and the keys X, Y and Z follow. This is not undone.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modeling.pivot")]
pub struct ChoosePivot {
    /// The point, or none to keep it.
    pub point: Option<Pivot>,
    /// The axes, or none to keep them.
    pub axes: Option<Axes>,
}

impl Action for ChoosePivot {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        if let Some(point) = self.point {
            ctx.session.insert(point);
        }
        let settings = ctx.session.get_or_default::<ToolSettings>();
        settings.axes = self.axes.unwrap_or(settings.axes);
        Ok(())
    }
}

/// How to show the action that chooses the pivot.
pub fn action() -> ActionLook<ChoosePivot> {
    ActionLook::new("Pivot point")
        .field(FieldLook::new("point", "Pivot point").variants(&POINTS))
        .field(FieldLook::new("axes", "Axes").variants(&AXES))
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
        let (axes, point) = (axes_list(ctx.session), point_list(ctx.session));
        axes.show(ui, |ui| {
            if let Some(chosen) = axes_lines(ui, ctx.session) {
                ctx.commands.act(&chosen);
            }
        });
        point.show(ui, |ui| {
            if let Some(chosen) = point_lines(ui, ctx.session) {
                ctx.commands.act(&chosen);
            }
        });
    }
}

/// The list of the axes, as it is now.
///
/// # Arguments
///
/// * `session` - What has the axes.
fn axes_list(session: &mut ResourceMap) -> List {
    let axes = session.get_or_default::<ToolSettings>().axes;
    List {
        name: "Axes",
        title: "Direction of the arrows",
        keys: ",",
        choices: AXES
            .map(|(_, label)| label)
            .into_iter()
            .zip(AXES_ICONS)
            .collect(),
        current: Axes::ALL.iter().position(|it| *it == axes),
    }
}

/// The list of the points, as it is now.
///
/// # Arguments
///
/// * `session` - What has the point.
fn point_list(session: &mut ResourceMap) -> List {
    let point = *session.get_or_default::<Pivot>();
    List {
        name: "Pivot",
        title: "Point to turn around",
        keys: ".",
        choices: POINTS
            .map(|(_, label)| label)
            .into_iter()
            .zip(POINT_ICONS)
            .collect(),
        current: Pivot::ALL.iter().position(|it| *it == point),
    }
}

/// The lines that choose the axes. Returns what the user just chose.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `session` - What has the axes.
pub fn axes_lines(ui: &mut Ui, session: &mut ResourceMap) -> Option<ChoosePivot> {
    let index = axes_list(session).lines(ui)?;
    Some(ChoosePivot {
        axes: Some(Axes::ALL[index]),
        ..ChoosePivot::default()
    })
}

/// The lines that choose the point. Returns what the user just chose.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `session` - What has the point.
pub fn point_lines(ui: &mut Ui, session: &mut ResourceMap) -> Option<ChoosePivot> {
    let index = point_list(session).lines(ui)?;
    Some(ChoosePivot {
        point: Some(Pivot::ALL[index]),
        ..ChoosePivot::default()
    })
}

/// A list to choose one thing, that a button of the toolbar and a key open.
struct List {
    /// The name of the button, in English.
    name: &'static str,
    /// What it is for, in English.
    title: &'static str,
    keys: &'static str,
    /// The names of what to choose from, in English, with their icons.
    choices: Vec<(&'static str, Icon)>,
    /// The place of what is chosen now.
    current: Option<usize>,
}

impl List {
    /// Draws the button.
    ///
    /// # Arguments
    ///
    /// * `ui` - The toolbar.
    /// * `lines` - Draws the lines of the list.
    fn show(&self, ui: &mut Ui, lines: impl FnOnce(&mut Ui)) {
        let current = self.current.and_then(|it| self.choices.get(it));
        let picker = ToolPicker {
            icon: None,
            name: tr(self.name),
            value: current.map_or("", |(label, _)| tr(label)),
            is_on: false,
            title: tr(self.title),
            keys: self.keys,
        };
        picker.show(ui, lines);
    }

    /// Draws what to choose from. Returns the place of what the user clicks, which closes the list.
    ///
    /// # Arguments
    ///
    /// * `ui` - The list.
    fn lines(&self, ui: &mut Ui) -> Option<usize> {
        let mut chosen = None;
        for (index, (label, icon)) in self.choices.iter().enumerate() {
            let entry = Entry::new(tr(label)).icon(*icon);
            let entry = entry.checked(self.current == Some(index));
            if entry.show(ui).clicked() {
                chosen = Some(index);
                ui.close();
            }
        }
        chosen
    }
}
