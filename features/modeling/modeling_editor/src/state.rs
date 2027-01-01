use crate::area::{Area, Mode};
use crate::drag::Drag;
use crate::menus::Line;
use crate::next_motion::NextMotion;
use crate::object_drag::ObjectDrag;
use crate::operations::Choice;
use crate::own_tool::OwnTool;
use crate::pick::Cage;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh};
use editor_api::WorldView;
use editor_api::egui::PointerButton;
use engine_api::Assets;
use engine_api::ecs::{Entity, Resource};
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::LastOperation;
use scene_types::GlobalTransform;
use std::collections::HashMap;
use std::sync::Arc;

/// What the user is doing in the workspace. It is in the session.
#[derive(Resource)]
#[resource(id = "modeling_editor.state")]
pub struct Modeling {
    /// The user changes the mesh of the main object, instead of the objects.
    pub is_editing: bool,
    pub selects: Domain,
    /// Shows and selects what is behind the surface too.
    pub sees_through: bool,
    /// An operation that follows the mouse.
    pub drag: Option<Drag>,
    pub object_drag: Option<ObjectDrag>,
    /// The motion that takes the place of the one that just ended.
    pub next_motion: Option<NextMotion>,
    pub area: Option<Area>,
    /// What the tools that select do to the rest of the selection, without other keys.
    pub effects: HashMap<OwnTool, Mode>,
    /// The one of what the user holds now.
    pub effect: Mode,
    /// The radius of the circle that selects, on the screen.
    pub circle: f32,
    /// The left button of the mouse is for a tool that a plugin brings, instead of selecting.
    pub has_tool: bool,
    /// The user is in the middle of something with this tool.
    pub is_tool_busy: bool,
    /// The copies that were just asked for follow the mouse once they are selected.
    pub moves_copies: bool,
    /// The button of the mouse that ended something is not released yet.
    pub ignores_mouse: bool,
    pub cage: Cage,
    /// The button of the mouse went down while a menu was open: it only closes it.
    pub closes_menu: bool,
    /// The tool of the workspace that the user holds.
    pub own_tool: OwnTool,
    /// The operation that the user holds as a tool.
    pub held_operation: Option<Choice>,
    /// What the user drags follows the mouse once it is selected.
    pub grabs: bool,
    /// The button of the mouse that was pressed for the cursor, until it is released.
    pub cursor_button: Option<PointerButton>,
    /// What the user clicked in a list over the view.
    pub asked: Option<Line>,
    /// What to select once an operation is done.
    pub awaited: Option<Awaited>,
    /// Pixels in a point of the screen.
    pub scale: f32,
}

impl Default for Modeling {
    fn default() -> Self {
        Self {
            is_editing: false,
            selects: Domain::Vertex,
            sees_through: false,
            drag: None,
            object_drag: None,
            next_motion: None,
            area: None,
            effects: HashMap::new(),
            effect: Mode::Replace,
            circle: 25.0,
            has_tool: false,
            is_tool_busy: false,
            moves_copies: false,
            ignores_mouse: false,
            cage: Cage::default(),
            closes_menu: false,
            own_tool: OwnTool::Select,
            held_operation: None,
            grabs: false,
            cursor_button: None,
            asked: None,
            awaited: None,
            scale: 1.0,
        }
    }
}

/// An operation whose result may not be made of what the user selects.
pub struct Awaited {
    /// The mesh before it.
    pub mesh: Arc<EditMesh>,
    pub operation: &'static str,
    /// The largest elements that it leaves selected.
    pub result: Domain,
}

/// The operation that a key started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Running {
    /// The id of the operation.
    pub operation: &'static str,
    /// What the user reads for the way to do it, in English. `None` for an operation on objects.
    pub label: Option<&'static str>,
}

impl Modeling {
    /// The operation that follows the mouse since the user pressed a key, or since they chose it in a menu. `None`
    /// while they pull a handle or use a tool.
    pub fn running(&self) -> Option<Running> {
        let drag = self.drag.as_ref().filter(|drag| !drag.motion().is_held());
        if let Some(drag) = drag {
            let choice = drag.choice();
            return Some(Running {
                operation: choice.look.id(),
                label: Some(choice.entry.label),
            });
        }
        let drag = self.object_drag.as_ref();
        let drag = drag.filter(|drag| !drag.motion().is_held())?;
        Some(Running {
            operation: drag.kind().operation(),
            label: None,
        })
    }

    /// Selects smaller elements if the operation that just ended leaves none of those that the user
    /// selects.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh now.
    /// * `last` - The last operation that ended.
    pub fn follow_result(&mut self, mesh: &Arc<EditMesh>, last: Option<&LastOperation>) {
        let is_new = |awaited: &mut Awaited| !Arc::ptr_eq(&awaited.mesh, mesh);
        let Some(awaited) = self.awaited.take_if(is_new) else {
            return;
        };
        let is_result = |last: &LastOperation| {
            last.look.id() == awaited.operation && Arc::ptr_eq(&last.result, mesh)
        };
        if !last.is_some_and(is_result) {
            return;
        }
        let selection = Selection::of(mesh);
        let largest = self.selects.min(awaited.result);
        let smaller = [Domain::Face, Domain::Edge, Domain::Vertex].into_iter();
        let mut smaller = smaller.filter(|it| *it <= largest);
        let is_there = |domain: &Domain| selection.list(*domain).contains(&true);
        self.selects = smaller.find(is_there).unwrap_or(self.selects);
    }

    /// The mesh that the user changes. `None` if they work on the objects.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `main` - The main object of the selection.
    pub fn edited(&self, world: WorldView, main: Option<Entity>) -> Option<Edited> {
        Edited::of(world, main?).filter(|_| self.is_editing)
    }

    /// Whether an operation or a zone follows the mouse.
    pub fn is_moving(&self) -> bool {
        self.drag.is_some() || self.object_drag.is_some() || self.area.is_some()
    }

    /// Whether an operation or objects follow the mouse.
    pub fn has_motion(&self) -> bool {
        self.drag.is_some() || self.object_drag.is_some()
    }

    /// Whether the mouse and the keys are for what already started.
    pub fn is_busy(&self) -> bool {
        self.is_tool_busy || self.next_motion.is_some() || self.is_moving()
    }
}

/// The mesh of an object, as it is now.
#[derive(Clone)]
pub struct Edited {
    pub object: Entity,
    pub path: String,
    pub mesh: Arc<EditMesh>,
    pub place: Affine3A,
}

impl Edited {
    /// The mesh of an object. `None` until the mesh is read, if the object has none, or
    /// if it is flat: the mouse means nothing in it.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `object` - The object.
    pub fn of(world: WorldView, object: Entity) -> Option<Self> {
        let path = world.get::<EditableMesh>(object)?.path.clone();
        let mesh = stored(world, &path)?;
        let place = world.get::<GlobalTransform>(object)?.affine;
        place.inverse().is_finite().then_some(Self {
            object,
            path,
            mesh,
            place,
        })
    }

    /// The middle of an edge, in the world.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    pub fn edge_center(&self, edge: u32) -> Vec3 {
        let [a, b] = self.mesh.edges()[edge as usize].map(|end| self.mesh.position(end));
        self.place.transform_point3(a.midpoint(b))
    }
}

/// The mesh of a file, once it is read.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `path` - The file.
pub fn stored(world: WorldView, path: &str) -> Option<Arc<EditMesh>> {
    let assets = world.resource::<Assets>()?;
    Some(assets.get::<StoredMesh>(path)?.0.clone())
}
