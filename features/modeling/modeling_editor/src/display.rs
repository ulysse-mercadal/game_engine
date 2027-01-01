//! What the user sees of the mesh that they edit, apart from its elements.

use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::egui::{Id, Ui};
use editor_api::ui_kit::{Entry, Number, Property, number, tr};
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, PanelContext};
use engine_api::ecs::{Component, Resource};
use modeling_editor_types::{MODELING, ShownHandles};
use modeling_types::MeshDetails;
use scene_editor_types::ViewDisplay;

/// What the user wants to see. It is in the session.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
#[resource(id = "modeling_editor.display")]
pub struct Display {
    /// How many elements there are, and how many are selected.
    pub counts: bool,
    pub measures: Measures,
    pub details: MeshDetails,
    /// The moving example of the tool that the user holds.
    pub lessons: bool,
    /// What the user drags to use a tool.
    pub handles: bool,
}

/// The sizes to write on what is selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measures {
    pub edge_lengths: bool,
    pub edge_angles: bool,
    pub face_areas: bool,
    pub corner_angles: bool,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            counts: true,
            measures: Measures::default(),
            details: MeshDetails::default(),
            lessons: true,
            handles: true,
        }
    }
}

/// Chooses what is drawn and written over the mesh that is edited in the modeling workspace: how many
/// elements there are, marks, sizes and normals. It is only a way to look: no mesh changes, and this is not
/// undone.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
#[component(id = "modeling.display")]
pub struct ChangeDisplay {
    /// How many vertices, edges and faces there are, and how many are selected.
    pub counts: Option<bool>,
    /// The edges where texture coordinates are cut.
    pub seams: Option<bool>,
    /// The edges that are never smooth.
    pub sharp_edges: Option<bool>,
    /// The edges that a subdivision keeps.
    pub creases: Option<bool>,
    /// The edges that a bevel modifier follows.
    pub bevel_weights: Option<bool>,
    /// The length of each selected edge.
    pub edge_lengths: Option<bool>,
    /// How much the surface turns at each selected edge.
    pub edge_angles: Option<bool>,
    /// The area of each selected face.
    pub face_areas: Option<bool>,
    /// The angle of each corner of the selected faces.
    pub corner_angles: Option<bool>,
    /// A line where each vertex looks.
    pub vertex_normals: Option<bool>,
    /// A line where light sees that each corner of a face looks.
    pub corner_normals: Option<bool>,
    /// A line where each face looks.
    pub face_normals: Option<bool>,
    /// The moving example of how to use the tool that the user holds.
    pub lessons: Option<bool>,
    /// What the user drags to use a tool, such as the arrows of the one that moves.
    pub handles: Option<bool>,
    /// The length of the lines of the normals.
    pub normal_length: Option<f32>,
}

/// Something that the user can show or hide.
struct Toggle {
    /// The name of the setting of the action.
    name: &'static str,
    label: &'static str,
    shown: fn(&mut Display) -> &mut bool,
    asked: fn(&mut ChangeDisplay) -> &mut Option<bool>,
}

const LABEL: &str = "Display";
const NORMALS: &str = "Normals";
const LENGTH: &str = "Length of the lines";

const COUNTS: Toggle = Toggle {
    name: "counts",
    label: "Counts",
    shown: |it| &mut it.counts,
    asked: |it| &mut it.counts,
};

const LESSONS: Toggle = Toggle {
    name: "lessons",
    label: "Example of the tool",
    shown: |it| &mut it.lessons,
    asked: |it| &mut it.lessons,
};

const HANDLES: Toggle = Toggle {
    name: "handles",
    label: "Handles of the tools",
    shown: |it| &mut it.handles,
    asked: |it| &mut it.handles,
};

/// The toggles that are together below a title.
const GROUPS: [(&str, &[Toggle]); 3] = [
    ("Edges with a mark", &MARKS),
    ("Sizes of the selection", &SIZES),
    (NORMALS, &DIRECTIONS),
];

const MARKS: [Toggle; 4] = [
    Toggle {
        name: "seams",
        label: "Seams",
        shown: |it| &mut it.details.seams,
        asked: |it| &mut it.seams,
    },
    Toggle {
        name: "sharp_edges",
        label: "Sharp edges",
        shown: |it| &mut it.details.sharp_edges,
        asked: |it| &mut it.sharp_edges,
    },
    Toggle {
        name: "creases",
        label: "Creases",
        shown: |it| &mut it.details.creases,
        asked: |it| &mut it.creases,
    },
    Toggle {
        name: "bevel_weights",
        label: "Bevels",
        shown: |it| &mut it.details.bevel_weights,
        asked: |it| &mut it.bevel_weights,
    },
];

const SIZES: [Toggle; 4] = [
    Toggle {
        name: "edge_lengths",
        label: "Lengths",
        shown: |it| &mut it.measures.edge_lengths,
        asked: |it| &mut it.edge_lengths,
    },
    Toggle {
        name: "edge_angles",
        label: "Between faces",
        shown: |it| &mut it.measures.edge_angles,
        asked: |it| &mut it.edge_angles,
    },
    Toggle {
        name: "face_areas",
        label: "Areas",
        shown: |it| &mut it.measures.face_areas,
        asked: |it| &mut it.face_areas,
    },
    Toggle {
        name: "corner_angles",
        label: "Corners",
        shown: |it| &mut it.measures.corner_angles,
        asked: |it| &mut it.corner_angles,
    },
];

const DIRECTIONS: [Toggle; 3] = [
    Toggle {
        name: "vertex_normals",
        label: "Normals of the vertices",
        shown: |it| &mut it.details.vertex_normals,
        asked: |it| &mut it.vertex_normals,
    },
    Toggle {
        name: "corner_normals",
        label: "Normals of the corners",
        shown: |it| &mut it.details.corner_normals,
        asked: |it| &mut it.corner_normals,
    },
    Toggle {
        name: "face_normals",
        label: "Normals of the faces",
        shown: |it| &mut it.details.face_normals,
        asked: |it| &mut it.face_normals,
    },
];

fn toggles() -> impl Iterator<Item = &'static Toggle> {
    let groups = GROUPS.iter().flat_map(|(_, toggles)| *toggles);
    [&COUNTS, &LESSONS, &HANDLES].into_iter().chain(groups)
}

impl Toggle {
    /// A line that is on or off.
    ///
    /// # Arguments
    ///
    /// * `ui` - The list.
    /// * `display` - What is shown now.
    /// * `change` - Gets what the user changes.
    fn ui(&self, ui: &mut Ui, display: &mut Display, change: &mut ChangeDisplay) {
        let is_shown = *(self.shown)(display);
        let entry = Entry::new(tr(self.label)).toggle(is_shown);
        if entry.show(ui).clicked() {
            *(self.asked)(change) = Some(!is_shown);
        }
    }
}

impl Action for ChangeDisplay {
    fn check(&self, _: &ActionContext) -> Result<(), ActionError> {
        let is_possible = |length: f32| length.is_finite() && length > 0.0;
        match self.normal_length.is_none_or(is_possible) {
            true => Ok(()),
            false => Err(ActionError::new(tr("A length has to be above zero"))),
        }
    }

    fn run(mut self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let display = ctx.session.get_or_default::<Display>();
        for toggle in toggles() {
            if let Some(asked) = *(toggle.asked)(&mut self) {
                *(toggle.shown)(display) = asked;
            }
        }
        let length = &mut display.details.normal_length;
        *length = self.normal_length.unwrap_or(*length);
        let handles = display.handles;
        ctx.session.insert(ShownHandles(handles));
        Ok(())
    }
}

/// How to show the action that changes what is seen.
pub fn action() -> ActionLook<ChangeDisplay> {
    let look = ActionLook::new(LABEL);
    let look = toggles().fold(look, |look, toggle| {
        look.field(FieldLook::new(toggle.name, toggle.label))
    });
    look.field(FieldLook::new("normal_length", LENGTH).unit("m"))
}

/// Reads whether the user wants the examples of the tools, once. What they chose stays the next times that they
/// open the editor.
///
/// # Arguments
///
/// * `ui` - Any part of the editor.
/// * `ctx` - What has the choice.
pub fn read_kept_lessons(ui: &Ui, ctx: &mut PanelContext) {
    if ctx.session.get::<KeptLessons>().is_none() {
        ctx.session.insert(KeptLessons);
        let kept = ui.data_mut(|data| data.get_persisted(kept_lessons()));
        let shown = &mut ctx.session.get_or_default::<Display>().lessons;
        *shown = kept.unwrap_or(*shown);
    }
}

/// Whether the example of a tool is beside a list. The one of the tool that the user holds hides meanwhile. It is in
/// the session.
#[derive(Resource)]
#[resource(id = "modeling_editor.lesson_beside")]
pub struct LessonBeside(pub bool);

/// What the user chose the last time was read. It is in the session.
#[derive(Resource)]
#[resource(id = "modeling_editor.kept_lessons")]
struct KeptLessons;

/// Where egui keeps whether the user wants the examples.
fn kept_lessons() -> Id {
    Id::unique("modeling.lessons")
}

/// Shows or hides the examples of the tools as the user asks, and remembers it.
///
/// # Arguments
///
/// * `ui` - Where they clicked.
/// * `ctx` - What the editor gives to what the user clicked.
/// * `is_on` - Whether to show them.
pub fn show_lessons(ui: &Ui, ctx: &mut PanelContext, is_on: bool) {
    ui.data_mut(|data| data.insert_persisted(kept_lessons(), is_on));
    ctx.commands.act(&ChangeDisplay {
        lessons: Some(is_on),
        ..ChangeDisplay::default()
    });
}

/// What the user can see of the mesh that they edit, in the list of what is drawn over the scene.
pub struct DisplayEntries;

impl ViewDisplay for DisplayEntries {
    fn order(&self) -> i32 {
        10
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        const WIDTH: f32 = 210.0;
        let mut display = *ctx.session.get_or_default::<Display>();
        let mut change = ChangeDisplay::default();
        COUNTS.ui(ui, &mut display, &mut change);
        LESSONS.ui(ui, &mut display, &mut change);
        HANDLES.ui(ui, &mut display, &mut change);
        Entry::separator(ui);
        for (title, toggles) in GROUPS {
            let mut shown = toggles.iter().map(|it| *(it.shown)(&mut display));
            let count = shown.by_ref().filter(|is_shown| *is_shown).count();
            let value = if count == 0 {
                String::new()
            } else {
                count.to_string()
            };
            Entry::new(tr(title)).value(&value).show_menu(ui, |ui| {
                ui.set_max_width(WIDTH);
                for toggle in toggles {
                    toggle.ui(ui, &mut display, &mut change);
                }
                if title == NORMALS {
                    change.normal_length = length(ui, display.details.normal_length);
                }
            });
        }
        if let Some(is_on) = change.lessons.take() {
            show_lessons(ui, ctx, is_on);
        }
        if change != ChangeDisplay::default() {
            ctx.commands.act(&change);
        }
    }
}

/// The length of the lines of the normals. Returns the new one if the user changes it.
///
/// # Arguments
///
/// * `ui` - The list.
/// * `now` - The length.
fn length(ui: &mut Ui, now: f32) -> Option<f32> {
    let look = Number {
        unit: "m",
        speed: 0.005,
        range: 0.001..=1000.0,
        ..Number::default()
    };
    let label = tr(LENGTH);
    let field = |ui: &mut Ui| number(ui, label, f64::from(now), &look);
    let edited = Property::new(label).show(ui, field).0;
    edited.map(|edited| edited.value as f32)
}
