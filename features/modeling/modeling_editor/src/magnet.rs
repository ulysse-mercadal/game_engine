//! What a movement stops on while the magnet is on.

use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::egui::Ui;
use editor_api::ui_kit::{
    Icon, Number, Property, caption, check_row, choice, number, tool_with_options, tr,
};
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, ToolbarPart};
use engine_api::ResourceMap;
use engine_api::ecs::{Component, Resource};
use modeling_editor_types::MODELING;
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

    /// The options, in their window.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `steps` - The size of the steps.
    /// * `change` - Gets what the user changes.
    fn ui(&self, ui: &mut Ui, steps: Snap, change: &mut ChangeMagnet) {
        let toggles = [
            ("Steps of the grid", self.steps, &mut change.steps),
            ("Vertices", self.vertices, &mut change.vertices),
            ("Edges", self.edges, &mut change.edges),
            ("Faces", self.faces, &mut change.faces),
        ];
        for (label, is_on, change) in toggles {
            let label = tr(label);
            let field = |ui: &mut Ui| check_row(ui, label, is_on);
            let is_clicked = Property::new(label).show(ui, field).0;
            *change = is_clicked.then_some(!is_on);
        }
        let label = tr("Point that stops");
        let names = POINTS.map(|(_, name)| tr(name));
        let current = names[self.held as usize];
        let field = |ui: &mut Ui| choice(ui, label, Some(current), &names);
        let chosen = Property::new(label).show(ui, field).0;
        change.held = chosen.map(|index| HeldPoint::ALL[index]);
        let sizes = [
            (DISTANCE, steps.distance, distance_look()),
            (ANGLE, steps.angle, angle_look()),
        ];
        let [distance, angle] = sizes.map(|(label, value, options)| {
            let label = tr(label);
            let field = |ui: &mut Ui| number(ui, label, f64::from(value), &options);
            let edited = Property::new(label).show(ui, field).0;
            edited.map(|edited| edited.value as f32)
        });
        change.distance = distance;
        change.angle = angle;
        caption(ui, tr("Turns and sizes always go by steps."));
    }
}

const LABEL: &str = "Snap";
const DISTANCE: &str = "Distance";
const ANGLE: &str = "Angle";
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
        let settings = ctx.session.get_or_default::<ToolSettings>();
        let mut change = ChangeMagnet::default();
        let help = tr("Snap: stop on steps or on a mesh");
        let (is_on, steps) = (settings.is_snapping, settings.snap);
        let is_clicked = tool_with_options(ui, Icon::Magnet, tr(LABEL), help, is_on, |ui| {
            magnet.ui(ui, steps, &mut change);
        });
        if is_clicked || change != ChangeMagnet::default() {
            ctx.commands.act(&change);
        }
    }
}
