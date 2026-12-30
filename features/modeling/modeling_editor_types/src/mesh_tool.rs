use crate::{Drawn, Gizmo, Handle, Lesson, Operate, ToolFamily, ToolSection, WorkOn};
use edit_mesh_types::{Domain, EditMesh};
use editor_api::ActionSettings;
use editor_api::egui::{Key, KeyboardShortcut, Pos2, Ui};
use editor_api::ui_kit::{Icon, Theme, is_pressed_on};
use engine_api::ResourceMap;
use engine_api::ecs::{Entity, Resource, Value};
use glam::{Affine3A, Vec3};
use scene_editor_types::{Projection, ToolContext, view_hint};
use std::sync::Arc;

engine_api::extension_point! {
    /// What the user holds in the view of the workspace, with a line in the panel of the tools for each.
    pub MeshTools("modeling.mesh_tools"): dyn MeshTool
}

/// Something that the user holds to work in the view with the mouse, such as a knife.
///
/// It only finds settings, from what the user does, and then runs an
/// [`Action`](editor_api::Action). What it has to remember meanwhile goes in the session.
pub trait MeshTool: Send + Sync {
    /// How the user finds it.
    fn look(&self) -> MeshToolLook;

    /// Draws over the image and reacts to the mouse, at each frame where the user has the tool.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - What the tool can read and change.
    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep;

    /// The handles around what is selected in the [example](MeshToolLook::lesson) of the tool.
    ///
    /// # Arguments
    ///
    /// * `gizmo` - Where they are, and their size.
    /// * `bounds` - The ends of the box around what is selected.
    fn handles(&self, gizmo: &Gizmo, bounds: [Vec3; 2]) -> Vec<Handle> {
        _ = (gizmo, bounds);
        Vec::new()
    }

    /// What the line of its [example](MeshToolLook::lesson) gives. `None` if the tool draws none.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh before the operation.
    /// * `places` - What the line goes through, in the world. The mesh is in the middle of the world.
    /// * `projection` - How the picture shows the world.
    fn drawn(&self, mesh: &EditMesh, places: &[Vec3], projection: &Projection) -> Option<Drawn> {
        _ = (mesh, places, projection);
        None
    }

    /// Forgets what the user started, when they take another tool. What they started before leaving the
    /// workspace goes on when they come back.
    ///
    /// # Arguments
    ///
    /// * `session` - What the tool remembers.
    fn leave(&self, session: &mut ResourceMap) {
        _ = session;
    }
}

/// How the user finds a [`MeshTool`].
#[derive(Clone, Debug, PartialEq)]
pub struct MeshToolLook {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    /// What the user reads for the tool, in English.
    pub label: &'static str,
    pub icon: Icon,
    /// Where the panel of the tools has it.
    pub section: &'static ToolSection,
    /// The tools that share its line in the panel. `None` for a line of its own.
    pub family: Option<&'static ToolFamily>,
    /// The one with the smallest number comes first in the section.
    pub order: i32,
    /// Keys that take the tool for a single use, while the mouse is over the view.
    pub shortcuts: Vec<KeyboardShortcut>,
    /// `None` for both.
    pub work_on: Option<WorkOn>,
    /// A click beside its handles selects, as without a tool.
    pub selects: bool,
    /// It draws the [shape](crate::ShapeToDraw) that the user chose in the window that adds a mesh, instead
    /// of having a line in the panel.
    pub draws_shapes: bool,
    /// What the tool does to a mesh. Its settings are in the panel of the tool, and the tool reads what the
    /// user chose in the [`ToolChoices`](crate::ToolChoices).
    pub operation: Option<ToolOperation>,
    /// Shows how to use it. The tool of a plugin gives its [handles](MeshTool::handles) or what its
    /// [line](MeshTool::drawn) gives, and says what it [does](Self::does) if it changes the mesh.
    pub lesson: Option<Lesson>,
}

/// The operation that a tool does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolOperation {
    /// Such as `mesh.knife`.
    pub id: &'static str,
    /// The names of the settings that the tool finds with the mouse. The user does not choose them.
    pub by_mouse: &'static [&'static str],
}

impl MeshToolLook {
    /// A tool for objects and for meshes, without shortcuts.
    ///
    /// # Arguments
    ///
    /// * `id` - A stable name, prefixed by the plugin.
    /// * `label` - What the user reads, in English.
    /// * `icon` - The icon of its line in the panel.
    /// * `section` - Where the panel has it.
    /// * `order` - Where it is in the section. The one with the smallest number comes first.
    pub fn new(
        id: &'static str,
        label: &'static str,
        icon: Icon,
        section: &'static ToolSection,
        order: i32,
    ) -> Self {
        Self {
            id,
            label,
            icon,
            section,
            family: None,
            order,
            shortcuts: Vec::new(),
            work_on: None,
            selects: false,
            draws_shapes: false,
            operation: None,
            lesson: None,
        }
    }

    /// Puts it behind the line of a family.
    ///
    /// # Arguments
    ///
    /// * `family` - The tools that do nearly the same.
    #[must_use]
    pub fn in_family(mut self, family: &'static ToolFamily) -> Self {
        self.family = Some(family);
        self
    }

    /// Also takes it with keys.
    ///
    /// # Arguments
    ///
    /// * `shortcut` - The keys.
    #[must_use]
    pub fn shortcut(mut self, shortcut: KeyboardShortcut) -> Self {
        self.shortcuts.push(shortcut);
        self
    }

    /// Lets the user select where the tool does nothing.
    #[must_use]
    pub fn selects(mut self) -> Self {
        self.selects = true;
        self
    }

    /// See [`draws_shapes`](Self::draws_shapes).
    #[must_use]
    pub fn draws_shapes(mut self) -> Self {
        self.draws_shapes = true;
        self
    }

    /// See [`operation`](Self::operation).
    ///
    /// # Arguments
    ///
    /// * `id` - The operation, such as `mesh.knife`.
    /// * `by_mouse` - The names of the settings that the tool finds with the mouse.
    #[must_use]
    pub fn does(mut self, id: &'static str, by_mouse: &'static [&'static str]) -> Self {
        self.operation = Some(ToolOperation { id, by_mouse });
        self
    }

    /// See [`lesson`](Self::lesson).
    ///
    /// # Arguments
    ///
    /// * `lesson` - The example to play.
    #[must_use]
    pub fn taught_by(mut self, lesson: Lesson) -> Self {
        self.lesson = Some(lesson);
        self
    }

    /// Only shows it while the user changes this.
    ///
    /// # Arguments
    ///
    /// * `work_on` - What the user changes.
    #[must_use]
    pub fn only_on(mut self, work_on: WorkOn) -> Self {
        self.work_on = Some(work_on);
        self
    }
}

/// What a tool does after a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolStep {
    /// Nothing is started: only the left button of the mouse is for the tool.
    Waits,
    /// The user is in the middle of something that needs every key and every button.
    Busy,
    /// What the user started just ended.
    Done,
}

/// The tool that the user holds. It is in the session.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[resource(id = "modeling.held_tool")]
pub struct HeldTool {
    /// `None` to select.
    pub id: Option<&'static str>,
    /// The user lets it go once they used it.
    pub is_for_once: bool,
}

/// Everything a [`MeshTool`] has access to.
pub struct MeshToolContext<'a, 'b> {
    pub tool: &'a mut ToolContext<'b>,
    /// The mesh that the user changes. `None` if they work on whole objects.
    pub edited: Option<MeshInView<'a>>,
    /// Whether the keys are for the view: the mouse is over it, and the user does not write.
    pub has_keys: bool,
}

impl MeshToolContext<'_, '_> {
    /// Where the user presses the left button of the mouse for the tool. `None` if they do not in this
    /// frame, or if it is for something else.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `is_busy` - Whether the tool was [busy](ToolStep::Busy): every button is for it.
    pub fn press(&self, ui: &Ui, is_busy: bool) -> Option<Pos2> {
        let view = self.tool.view;
        let pressed = ui.input(|input| {
            let is_pressed = input.pointer.primary_pressed() && (is_busy || !input.modifiers.alt);
            input.pointer.interact_pos().filter(|_| is_pressed)
        });
        pressed.filter(|place| match is_busy {
            true => view.rect.contains(*place),
            false => is_pressed_on(ui, view, *place),
        })
    }

    /// Whether the user just pressed a key for the tool, without others.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `key` - The key.
    pub fn is_pressed(&self, ui: &Ui, key: Key) -> bool {
        self.has_keys && ui.input(|input| input.modifiers.is_none() && input.key_pressed(key))
    }

    /// Tells what the user can do, at the bottom of the view.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `text` - What happens, in the language of the user.
    /// * `help` - The keys and the buttons to use, in the language of the user.
    pub fn hint(&self, ui: &mut Ui, text: &str, help: &str) {
        let ink = Theme::of(ui).muted;
        view_hint(ui, self.tool.view.rect, text, help, ink);
    }
}

/// The mesh that the user changes, as they see it.
#[derive(Clone)]
pub struct MeshInView<'a> {
    pub object: Entity,
    pub mesh: Arc<EditMesh>,
    /// Where the object is.
    pub place: Affine3A,
    /// The kind of the elements that they select.
    pub selects: Domain,
    /// Finds what is under the mouse.
    pub sight: &'a dyn MeshSight,
}

/// Finds what the user sees of a mesh. What hides behind it is only found if they see through it.
pub trait MeshSight {
    /// The vertex, the edge or the face that the user means. `None` if nothing is near.
    ///
    /// # Arguments
    ///
    /// * `domain` - The kind of the element.
    /// * `pointer` - Where the mouse is.
    fn at(&self, domain: Domain, pointer: Pos2) -> Option<u32>;

    /// The point of an edge that is the closest to a place of the screen, in the mesh.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    /// * `pointer` - The place.
    fn on_edge(&self, edge: u32, pointer: Pos2) -> Vec3;

    /// The point of the surface that is seen at a place of the screen, in the mesh.
    ///
    /// # Arguments
    ///
    /// * `pointer` - The place.
    fn on_surface(&self, pointer: Pos2) -> Option<Vec3>;
}

/// Where the mouse is on a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aimed {
    /// In the mesh.
    pub place: Vec3,
    /// What is there. `None` beside the mesh.
    pub on: Option<Domain>,
}

impl MeshInView<'_> {
    /// How close to the mouse something has to be to hold it, in points of the screen.
    pub const REACH: f32 = 9.0;

    /// What changes the mesh.
    ///
    /// # Arguments
    ///
    /// * `kind` - The operation.
    /// * `settings` - Its settings.
    pub fn operate(&self, kind: &str, settings: Value) -> Operate {
        Operate {
            object: Some(self.object),
            kind: kind.to_owned(),
            settings: ActionSettings(settings),
            ..Operate::default()
        }
    }

    /// Where a point of the mesh is on the screen. `None` if it is behind the eye.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `place` - The point.
    pub fn on_screen(&self, ctx: &ToolContext, place: Vec3) -> Option<Pos2> {
        ctx.projection.point(self.place.transform_point3(place))
    }

    /// The point of the mesh that the user means: a vertex or an edge that is very close to the mouse,
    /// or else what is under it. Beside the mesh, it is as far from the user as its middle.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `pointer` - Where the mouse is.
    /// * `middles` - Only takes the middles of the edges.
    pub fn aim(&self, ctx: &ToolContext, pointer: Pos2, middles: bool) -> Option<Aimed> {
        let is_close = |place: &Vec3| {
            let shown = self.on_screen(ctx, *place);
            shown.is_some_and(|shown| shown.distance(pointer) <= Self::REACH)
        };
        let vertex = || {
            let vertex = self
                .sight
                .at(Domain::Vertex, pointer)
                .filter(|_| !middles)?;
            let place = Some(self.mesh.position(vertex)).filter(is_close)?;
            Some(Aimed {
                place,
                on: Some(Domain::Vertex),
            })
        };
        let edge = || {
            let edge = self.sight.at(Domain::Edge, pointer)?;
            let place = Some(self.sight.on_edge(edge, pointer)).filter(is_close)?;
            let [a, b] = self.mesh.edges()[edge as usize].map(|end| self.mesh.position(end));
            Some(Aimed {
                place: if middles { a.midpoint(b) } else { place },
                on: Some(Domain::Edge),
            })
        };
        let any = vertex().or_else(edge);
        any.or_else(|| self.under(ctx, pointer))
    }

    /// The point of the surface that is under the mouse. Beside the mesh, it is as far from the user as
    /// its middle.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `pointer` - Where the mouse is.
    pub fn under(&self, ctx: &ToolContext, pointer: Pos2) -> Option<Aimed> {
        if let Some(place) = self.sight.on_surface(pointer) {
            return Some(Aimed {
                place,
                on: Some(Domain::Face),
            });
        }
        let center = self.place.transform_point3(center(&self.mesh));
        let place = ctx.projection.level_with(pointer, center)?;
        Some(Aimed {
            place: self.place.inverse().transform_point3(place),
            on: None,
        })
    }
}

/// The middle of the box around a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn center(mesh: &EditMesh) -> Vec3 {
    let around = mesh.positions().iter().map(|place| (*place, *place));
    let around = around.reduce(|(low, high), (place, _)| (low.min(place), high.max(place)));
    around.map_or(Vec3::ZERO, |(low, high)| low.midpoint(high))
}
