//! What a movement stops on while the magnet is on.

use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Entry, Icon, Number, ToolPicker, number, tr};
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, ToolbarPart};
use engine_api::ResourceMap;
use engine_api::ecs::{Component, Resource};
use modeling_editor_types::{MODELING, MagnetOptions};
use scene_editor_types::{Snap, ToolSettings};

/// The part of what moves that goes on what the magnet finds.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum HeldPoint {
    /// The vertex that is the closest to it.
    #[default]
    Closest,
    /// The point that things turn around.
    Pivot,
    /// The last selected element.
    Active,
}

impl HeldPoint {
    const ALL: [Self; 3] = [Self::Closest, Self::Pivot, Self::Active];
}

/// What a movement stops on, among what is under the mouse. It is in the session.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
#[resource(id = "modeling_editor.magnet")]
pub struct Magnet {
    /// Goes by steps where there is nothing else to stop on.
    pub steps: bool,
    pub vertices: bool,
    pub edges: bool,
    pub faces: bool,
    pub held: HeldPoint,
}

/// What a movement follows now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stops {
    pub steps: Snap,
    pub magnet: Magnet,
}

impl Default for Magnet {
    fn default() -> Self {
        Self {
            steps: true,
            vertices: false,
            edges: false,
            faces: false,
            held: HeldPoint::Closest,
        }
    }
}

impl Magnet {
    /// Whether a movement can stop on a mesh.
    pub fn finds_meshes(&self) -> bool {
        self.vertices || self.edges || self.faces
    }

    /// What it finds, in the order of the menu.
    fn targets(&self) -> [bool; 4] {
        [self.steps, self.vertices, self.edges, self.faces]
    }

    /// The entries of its menu.
    ///
    /// # Arguments
    ///
    /// * `ui` - The menu.
    /// * `settings` - Whether it is on, and the size of the steps.
    /// * `change` - Gets what the user changes.
    fn ui(&self, ui: &mut Ui, settings: &ToolSettings, change: &mut ChangeMagnet) {
        let is_on = settings.is_snapping;
        let none = Entry::new(tr("No")).icon(Icon::Close).checked(!is_on);
        if none.show(ui).clicked() && is_on {
            change.is_on = Some(false);
        }
        let known = self.targets();
        for (index, (label, icon)) in TARGETS.into_iter().enumerate() {
            let is_found = is_on && known[index];
            let entry = Entry::new(tr(label)).icon(icon).toggle(is_found);
            if entry.show(ui).clicked() {
                let mut new = if is_on { known } else { [false; 4] };
                new[index] = !is_found;
                change.is_on = Some(new.contains(&true));
                if new.contains(&true) {
                    let [steps, vertices, edges, faces] = new.map(Some);
                    (change.steps, change.vertices) = (steps, vertices);
                    (change.edges, change.faces) = (edges, faces);
                }
            }
        }
        if !is_on {
            return;
        }
        Entry::separator(ui);
        let mut size = |label: &str, value: f32, options: Number| {
            let label = tr(label);
            let field = |ui: &mut Ui| number(ui, label, f64::from(value), &options);
            let edited = Entry::new(label).show_field(ui, field);
            edited.map(|edited| edited.value as f32)
        };
        if self.steps {
            change.distance = size(DISTANCE, settings.snap.distance, distance_look());
        }
        change.angle = size(ANGLE, settings.snap.angle, angle_look());
        if self.finds_meshes() {
            let held = tr(POINTS[self.held as usize].1);
            let entry = Entry::new(tr("Point that stops")).icon(Icon::Pivot);
            entry.value(held).show_menu(ui, |ui| {
                for (point, (_, label)) in HeldPoint::ALL.into_iter().zip(POINTS) {
                    let entry = Entry::new(tr(label)).checked(point == self.held);
                    if entry.show(ui).clicked() {
                        change.held = Some(point);
                    }
                }
            });
        }
    }
}

/// What a movement can stop on, in the order of [`Magnet::targets`].
const TARGETS: [(&str, Icon); 4] = [
    ("Grid", Icon::Grid),
    ("Vertex", Icon::Vertex),
    ("Edge", Icon::Edge),
    ("Surface", Icon::Face),
];

const LABEL: &str = "Snap";
const DISTANCE: &str = "Step";
const ANGLE: &str = "Angle step";
/// The names of the points, in the code and for the user.
const POINTS: [(&str, &str); 3] = [
    ("Closest", "Closest vertex"),
    ("Pivot", "Pivot point"),
    ("Active", "Active element"),
];

fn distance_look() -> Number {
    Number {
        unit: "m",
        range: 0.001..=1000.0,
        ..Number::default()
    }
}

fn angle_look() -> Number {
    Number {
        unit: "°",
        decimals: 0,
        speed: 0.2,
        range: 1.0..=180.0,
        ..Number::default()
    }
}

/// Changes what movements stop on in the modeling workspace. Without any setting, turns the magnet on or
/// off. This is not undone.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "modeling.magnet")]
pub struct ChangeMagnet {
    /// Whether movements stop on something without holding the command key.
    pub is_on: Option<bool>,
    /// Whether they go by steps where there is nothing else to stop on.
    pub steps: Option<bool>,
    /// Whether they stop on the vertex under the mouse.
    pub vertices: Option<bool>,
    /// Whether they stop on the edge under the mouse.
    pub edges: Option<bool>,
    /// Whether they stop on the face under the mouse.
    pub faces: Option<bool>,
    /// The part of what moves that goes there.
    pub held: Option<HeldPoint>,
    /// How far a step goes.
    pub distance: Option<f32>,
    /// How much a step turns, in degrees.
    pub angle: Option<f32>,
}

impl Action for ChangeMagnet {
    fn check(&self, _: &ActionContext) -> Result<(), ActionError> {
        let mut sizes = [self.distance, self.angle].into_iter().flatten();
        match sizes.all(|size| size.is_finite() && size > 0.0) {
            true => Ok(()),
            false => Err(ActionError::new(tr("A step has to be above zero"))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let is_toggle = self == Self::default();
        let settings = ctx.session.get_or_default::<ToolSettings>();
        let is_on = self.is_on.unwrap_or(settings.is_snapping != is_toggle);
        settings.is_snapping = is_on;
        let steps = &mut settings.snap;
        steps.distance = self.distance.unwrap_or(steps.distance);
        steps.angle = self.angle.unwrap_or(steps.angle);
        let magnet = ctx.session.get_or_default::<Magnet>();
        *magnet = Magnet {
            steps: self.steps.unwrap_or(magnet.steps),
            vertices: self.vertices.unwrap_or(magnet.vertices),
            edges: self.edges.unwrap_or(magnet.edges),
            faces: self.faces.unwrap_or(magnet.faces),
            held: self.held.unwrap_or(magnet.held),
        };
        Ok(())
    }
}

/// How to show the action that changes the magnet.
pub fn action() -> ActionLook<ChangeMagnet> {
    ActionLook::new(LABEL)
        .field(FieldLook::new("steps", "Steps of the grid"))
        .field(FieldLook::new("vertices", "Vertices"))
        .field(FieldLook::new("edges", "Edges"))
        .field(FieldLook::new("faces", "Faces"))
        .field(FieldLook::new("held", "Point that stops").variants(&POINTS))
        .field(FieldLook::new("distance", DISTANCE).unit("m"))
        .field(FieldLook::new("angle", ANGLE).unit("°"))
}

/// What a movement stops on now. `None` to move freely. The command key does the opposite of the button.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `session` - What the editor remembers.
pub fn stops(ui: &Ui, session: &mut ResourceMap) -> Option<Stops> {
    let is_opposite = ui.input(|input| input.modifiers.command);
    let settings = session.get_or_default::<ToolSettings>().clone();
    let magnet = *session.get_or_default::<Magnet>();
    let distance = match magnet.steps {
        true => settings.snap.distance,
        false => 0.0,
    };
    (settings.is_snapping != is_opposite).then_some(Stops {
        steps: Snap {
            distance,
            ..settings.snap
        },
        magnet,
    })
}

pub struct MagnetToggle;

impl ToolbarPart for MagnetToggle {
    fn order(&self) -> i32 {
        48
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let magnet = *ctx.session.get_or_default::<Magnet>();
        let settings = ctx.session.get_or_default::<ToolSettings>().clone();
        let mut change = ChangeMagnet::default();
        let is_on = settings.is_snapping;
        let found = TARGETS.iter().zip(magnet.targets());
        let found = found.filter_map(|((label, _), is_found)| is_found.then_some(tr(label)));
        let found: Vec<_> = found.collect();
        let value = match is_on {
            true => found.join(", "),
            false => tr("No").to_owned(),
        };
        let picker = ToolPicker {
            icon: Some(Icon::Magnet),
            name: tr("Magnet"),
            value: &value,
            is_on,
            title: tr("Stick to"),
            keys: "",
        };
        picker.show(ui, |ui| {
            magnet.ui(ui, &settings, &mut change);
            if is_on {
                for option in ctx.extensions.get::<MagnetOptions>() {
                    option.call(|option| option.ui(ui, ctx));
                }
            }
        });
        if change != ChangeMagnet::default() {
            ctx.commands.act(&change);
        }
    }
}
