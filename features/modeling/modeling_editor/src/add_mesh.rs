//! The window that adds a mesh: its types come from the plugins, as operations of the menu [`ADD`].

use crate::held_tool::hold;
use crate::keys;
use crate::menus::Line;
use crate::operations::{Choice, choices};
use editor_api::egui::{Id, RichText, Ui, vec2};
use editor_api::ui_kit::{
    Icon, Property, Theme, caption, icon_tile, segments, semibold, tr, window_at_pointer,
};
use editor_api::{ActionRequest, ActionSettings, WorldView};
use engine_api::ecs::{Entity, Resource, Value};
use engine_api::{Extensions, ResourceMap};
use modeling_editor_types::menus::ADD;
use modeling_editor_types::{AddMesh, HeldTool, MeshTools, Operate, ShapeToDraw, WorkOn};
use scene_editor_types::ToolContext;

/// Where the next mesh goes. It is in the session.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[resource(id = "modeling_editor.add_place")]
enum AddPlace {
    /// At the origin of the scene, or in the middle of the mesh that the user changes.
    #[default]
    Center,
    /// The user draws it in the view.
    Mouse,
}

/// What the window can read and change.
pub struct Adding<'a> {
    pub world: WorldView<'a>,
    pub extensions: &'a Extensions,
    pub session: &'a mut ResourceMap,
    /// The object whose mesh gets the shape. `None` to add another object.
    pub edited: Option<Entity>,
}

/// Opens the window under the mouse when its keys are pressed.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `edited` - The object whose mesh they change, if they do.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
pub fn add_by_key(ui: &Ui, ctx: &mut ToolContext, edited: Option<Entity>, is_over: bool) {
    if is_over {
        let keys = ADD.shortcuts.iter();
        keys.for_each(|shortcut| ctx.commands.hold_shortcut(*shortcut));
    }
    let opens = is_over && keys::is_pressed(ui, ADD.shortcuts);
    let mut adding = Adding {
        world: ctx.world,
        extensions: ctx.extensions,
        session: ctx.session,
        edited,
    };
    let id = Id::unique("modeling add");
    let mut request = None;
    window_at_pointer(ui, id, opens, |ui| request = adding.ui(ui));
    if let Some(request) = request {
        ctx.commands.request(request);
    }
}

impl Adding<'_> {
    /// Shows the types. Returns what adds the one that the user clicks, unless they draw it.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    pub fn ui(&mut self, ui: &mut Ui) -> Option<ActionRequest> {
        const TILE: f32 = 92.0;
        const GAP: f32 = 6.0;
        const COLUMNS: usize = 3;
        ui.set_width(COLUMNS as f32 * (TILE + GAP) - GAP);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        title(ui);
        let mut chosen = None;
        let lines = self.lines();
        for line in lines.chunks(COLUMNS) {
            ui.horizontal(|ui| {
                for line in line {
                    let icon = line.icon().unwrap_or(Icon::Mesh);
                    if icon_tile(ui, icon, tr(line.label()), TILE).clicked() {
                        chosen = Some(line.clone());
                    }
                }
            });
        }
        let drawer = drawer(self.extensions);
        let place = match drawer {
            Some(_) => self.choose_place(ui),
            None => AddPlace::Center,
        };
        let line = chosen?;
        ui.close();
        self.add(line, drawer.filter(|_| place == AddPlace::Mouse))
    }

    /// The types, in the order of the plugins. Those that are only for whole objects are at the end.
    fn lines(&self) -> Vec<Line> {
        let mut choices = choices(self.world, self.extensions);
        choices.retain(|choice| self.edited.is_none() || !choice.entry.is_for_objects);
        choices.sort_by_key(|choice| choice.entry.is_for_objects);
        let work_on = match self.edited {
            Some(_) => WorkOn::Mesh,
            None => WorkOn::Objects,
        };
        let mut lines = Line::all(choices, self.extensions, work_on);
        lines.retain(|line| line.is_in(&ADD));
        lines
    }

    /// Shows where the mesh goes, and lets the user change it.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    fn choose_place(&mut self, ui: &mut Ui) -> AddPlace {
        let place = self.session.get_or_default::<AddPlace>();
        let names = [tr("At the center"), tr("With the mouse")];
        let label = tr("Put it");
        let (clicked, _) = Property::new(label).show(ui, |ui| {
            segments(ui, label, usize::from(*place == AddPlace::Mouse), &names)
        });
        match clicked {
            Some(0) => *place = AddPlace::Center,
            Some(_) => *place = AddPlace::Mouse,
            None => {}
        }
        caption(
            ui,
            tr(match place {
                AddPlace::Center => {
                    "The mesh is there at once. Its settings are in \"Last operation\"."
                }
                AddPlace::Mouse => "Choose a type, then draw its base and its height in the view.",
            }),
        );
        *place
    }

    /// What adds a mesh, or `None` once the user has the tool to draw it.
    ///
    /// # Arguments
    ///
    /// * `line` - The type that the user chose.
    /// * `drawer` - The tool that draws it. `None` to add it at once.
    fn add(&mut self, line: Line, drawer: Option<&'static str>) -> Option<ActionRequest> {
        let choice = match line {
            Line::Operation(choice) => choice,
            Line::Action(action) => return Some(action.request),
        };
        let settings = choice.settings(self.world, None).unwrap_or_default();
        if let Some(tool) = drawer {
            self.draw(&choice, settings, tool);
            return None;
        }
        Some(match self.edited {
            Some(object) => ActionRequest::new(
                &Operate {
                    object: Some(object),
                    kind: choice.look.id().to_owned(),
                    settings: ActionSettings(settings),
                    ..Operate::default()
                },
                None,
            ),
            None => ActionRequest::new(
                &AddMesh {
                    kind: choice.look.id().to_owned(),
                    settings: ActionSettings(settings),
                    ..AddMesh::default()
                },
                None,
            ),
        })
    }

    /// Gives the user the tool that draws a shape, for once.
    ///
    /// # Arguments
    ///
    /// * `choice` - The shape.
    /// * `settings` - The settings of its operation.
    /// * `tool` - The tool.
    fn draw(&mut self, choice: &Choice, settings: Value, tool: &'static str) {
        let held = HeldTool {
            id: Some(tool),
            is_for_once: true,
        };
        hold(self.extensions, self.session, held);
        self.session.insert(ShapeToDraw {
            label: choice.entry.label,
            kind: choice.look.id(),
            settings,
        });
    }
}

/// The tool that draws shapes in the view, if a plugin brings one.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
fn drawer(extensions: &Extensions) -> Option<&'static str> {
    let tools = extensions.get::<MeshTools>();
    let mut looks = tools.filter_map(|tool| tool.call(|tool| tool.look()));
    looks.find(|look| look.draws_shapes).map(|look| look.id)
}

/// The line at the top of the window.
///
/// # Arguments
///
/// * `ui` - The window.
fn title(ui: &mut Ui) {
    let text = Theme::of(ui).text;
    let title = RichText::new(tr("Add a mesh"));
    ui.label(title.font(semibold(13.0)).color(text));
}
