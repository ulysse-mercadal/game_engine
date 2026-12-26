use crate::actions::Sculpt;
use crate::target::Target;
use edit_mesh_types::EditMesh;
use editor_api::WorldView;
use engine_api::ecs::{Entity, Resource};
use engine_api::{Task, Tasks};
use modeling_types::{MeshInSculpt, Modified, ModifiedMeshes, MoveDrawn, SculptLook};
use sculpt_types::{DrawnSurface, SculptSurface};
use std::sync::Arc;

/// Keeps the surface that the user sculpts, with what is drawn for it. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "sculpt.sculptor")]
pub struct Sculptor {
    object: Option<Entity>,
    /// `None` until it was prepared in the background.
    clay: Option<Clay>,
    running: Option<Task<Clay>>,
    /// The strokes of this frame.
    done: Vec<Done>,
}

/// A surface that is ready to be sculpted.
pub struct Clay {
    /// What it looks like, out of a stroke.
    pub mesh: Arc<EditMesh>,
    pub surface: SculptSurface,
    drawn: DrawnSurface,
    /// The meshes of the renderer.
    names: Vec<String>,
}

/// A stroke that the user made, for its action not to make it again.
struct Done {
    action: Sculpt,
    before: Arc<EditMesh>,
    after: Arc<EditMesh>,
}

impl Sculptor {
    /// Follows the mesh of the object that is sculpted. Returns whether the surface is ready, and what to move in what
    /// is drawn.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `target` - What the user sculpts.
    pub fn follow(&mut self, world: WorldView, target: &Target) -> (bool, Option<MoveDrawn>) {
        self.done.clear();
        if self.object != Some(target.object) {
            *self = Self {
                object: Some(target.object),
                ..Self::default()
            };
        }
        if let Some(result) = self.running.as_ref().and_then(Task::take) {
            self.clay = result.ok();
            self.running = None;
        }
        let Some(look) = world.resource::<MeshInSculpt>().map(|it| it.look.clone()) else {
            return (false, None);
        };
        let clay = self.clay.as_mut();
        let followed = clay.and_then(|clay| clay.follow(&look, &target.mesh));
        if followed.is_none() && self.running.is_none() {
            self.running = Clay::prepare(world, &look, target);
        }
        (followed.is_some(), followed.flatten())
    }

    /// The surface as it was found last.
    pub fn clay(&mut self) -> Option<&mut Clay> {
        self.clay.as_mut()
    }

    /// Whether the surface is being prepared.
    pub fn is_waiting(&self) -> bool {
        self.object.is_some() && self.clay.is_none()
    }

    /// Forgets the surface, to start again from the mesh of the object. Returns what tells that nobody knows what is
    /// drawn.
    pub fn start_again(&mut self) -> MoveDrawn {
        self.clay = None;
        MoveDrawn::default()
    }

    /// Ends a stroke: the surface becomes a mesh. Returns whether something changed.
    ///
    /// # Arguments
    ///
    /// * `action` - What makes the same stroke.
    pub fn keep(&mut self, action: &Sculpt) -> bool {
        let Some(clay) = &mut self.clay else {
            return false;
        };
        if clay.surface.mesh().positions() == clay.mesh.positions() {
            return false;
        }
        let after = Arc::new(clay.surface.mesh().clone());
        let before = std::mem::replace(&mut clay.mesh, after.clone());
        self.done.push(Done {
            action: action.clone(),
            before,
            after,
        });
        true
    }

    /// The result of an action, if the user just made it with the mouse.
    ///
    /// # Arguments
    ///
    /// * `action` - The action.
    /// * `mesh` - What it changes.
    pub fn result(&self, action: &Sculpt, mesh: &Arc<EditMesh>) -> Option<Arc<EditMesh>> {
        let is_it = |done: &&Done| Arc::ptr_eq(&done.before, mesh) && done.action == *action;
        self.done.iter().find(is_it).map(|done| done.after.clone())
    }
}

impl Clay {
    /// Prepares the surface in the background. `None` while the mesh that is drawn is another one.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `look` - What is drawn.
    /// * `target` - What the user sculpts.
    fn prepare(world: WorldView, look: &SculptLook, target: &Target) -> Option<Task<Self>> {
        let modified = world.resource::<ModifiedMeshes>()?;
        let modified = modified.0.get(&target.object)?.clone();
        let is_ready = is(look, &target.mesh) && Arc::ptr_eq(&modified.mesh, &target.mesh);
        let tasks = world.resource::<Tasks>()?;
        is_ready.then(|| tasks.start(move || Self::new(&modified)))
    }

    /// The surface of an object, that takes a while for a dense one.
    ///
    /// # Arguments
    ///
    /// * `modified` - What is drawn for it.
    fn new(modified: &Modified) -> Self {
        let surface = SculptSurface::new(&modified.mesh);
        let corners: Vec<_> = modified.corners.values().map(|it| &it[..]).collect();
        Self {
            mesh: modified.mesh.clone(),
            drawn: DrawnSurface::new(&surface, &corners),
            names: modified.corners.keys().cloned().collect(),
            surface,
        }
    }

    /// Becomes another version of the same mesh, such as the one before a stroke that was undone. Returns what to move
    /// in what is drawn, if that is not up to date. `None` if this has to be prepared again, or to wait.
    ///
    /// # Arguments
    ///
    /// * `look` - What is drawn.
    /// * `mesh` - The new version.
    fn follow(&mut self, look: &SculptLook, mesh: &Arc<EditMesh>) -> Option<Option<MoveDrawn>> {
        let is_drawn = is(look, mesh);
        if Arc::ptr_eq(&self.mesh, mesh) {
            return is_drawn.then_some(None);
        }
        let was_drawn = is(look, &self.mesh);
        if !(is_drawn || was_drawn) || !self.mesh.is_moved_copy(mesh) {
            return None;
        }
        self.mesh = mesh.clone();
        let moved = self.take_back();
        Some((!is_drawn).then_some(moved))
    }

    /// Moves what is drawn.
    ///
    /// # Arguments
    ///
    /// * `changed` - The vertices that changed, that can be there several times.
    /// * `look` - What is drawn then.
    pub fn moved(&self, changed: &[u32], look: SculptLook) -> MoveDrawn {
        let mut changed = changed.to_vec();
        changed.sort_unstable();
        changed.dedup();
        let moves = self.drawn.redraw(&self.surface, &changed);
        MoveDrawn {
            meshes: self.names.iter().cloned().zip(moves).collect(),
            look,
        }
    }

    /// Becomes the mesh that it was out of a stroke. Returns what to move in what is drawn.
    pub fn take_back(&mut self) -> MoveDrawn {
        let changed = self.surface.move_to(&self.mesh);
        self.moved(&changed, SculptLook::Mesh(self.mesh.clone()))
    }
}

/// Whether what is drawn is a mesh.
///
/// # Arguments
///
/// * `look` - What is drawn.
/// * `mesh` - The mesh.
fn is(look: &SculptLook, mesh: &Arc<EditMesh>) -> bool {
    matches!(look, SculptLook::Mesh(drawn) if Arc::ptr_eq(drawn, mesh))
}
