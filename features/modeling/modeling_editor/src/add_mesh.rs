//! The window that adds a mesh: its types come from the plugins, as operations of the menu [`ADD`].

use crate::keys;
use crate::menus::Line;
use crate::operations::choices;
use editor_api::egui::{Id, RichText, Ui, vec2};
use editor_api::ui_kit::{Icon, Theme, icon_tile, semibold, tr, window_in_center};
use editor_api::{ActionRequest, ActionSettings, WorldView};
use engine_api::Extensions;
use engine_api::ecs::Entity;
use modeling_editor_types::menus::ADD;
use modeling_editor_types::{AddMesh, Operate, ShapeToDraw, WorkOn};
use scene_editor_types::ToolContext;

/// What the window can read and change.
pub struct Adding<'a> {
    pub world: WorldView<'a>,
    pub extensions: &'a Extensions,
    /// The object whose mesh gets the shape. `None` to add another object.
    pub edited: Option<Entity>,
}

/// The id of the window.
pub fn add_window() -> Id {
    Id::unique("modeling add")
}

/// Shows the window once its keys are pressed, or once the button of the panel opened it.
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
    let adding = Adding {
        world: ctx.world,
        extensions: ctx.extensions,
        edited,
    };
    let mut request = None;
    window_in_center(ui, add_window(), opens, |ui| request = adding.ui(ui));
    if let Some(request) = request {
        ctx.commands.request(request);
    }
}

impl Adding<'_> {
    /// Shows the types. Returns what adds the one that the user clicks.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    pub fn ui(&self, ui: &mut Ui) -> Option<ActionRequest> {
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
        let line = chosen?;
        ui.close();
        self.add(line)
    }

    /// The types, in the order of the plugins. Those that are only for whole objects are at the end.
    pub fn lines(&self) -> Vec<Line> {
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

    /// What adds a mesh.
    ///
    /// # Arguments
    ///
    /// * `line` - The type that the user chose.
    pub fn add(&self, line: Line) -> Option<ActionRequest> {
        let choice = match line {
            Line::Operation(choice) => choice,
            Line::Action(action) => return Some(action.request),
            Line::Object(_) | Line::Tool(_) => return None,
        };
        let settings = choice.settings(self.world, None).unwrap_or_default();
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
}

/// The shapes that the user can draw, in the order of the window.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `extensions` - What the plugins bring to the editor.
pub fn shapes_to_draw(world: WorldView, extensions: &Extensions) -> Vec<ShapeToDraw> {
    let mut choices = choices(world, extensions);
    choices.retain(|choice| {
        choice.entry.menu.is_some_and(|menu| menu.id == ADD.id) && !choice.entry.is_for_objects
    });
    let shapes = choices.into_iter().map(|choice| ShapeToDraw {
        label: choice.entry.label,
        kind: choice.look.id(),
        settings: choice.settings(world, None).unwrap_or_default(),
    });
    shapes.collect()
}

/// The line at the top of the window.
///
/// # Arguments
///
/// * `ui` - The window.
fn title(ui: &mut Ui) {
    let text = Theme::of(ui).text;
    let title = RichText::new(tr("Add a shape"));
    ui.label(title.font(semibold(13.0)).color(text));
}
