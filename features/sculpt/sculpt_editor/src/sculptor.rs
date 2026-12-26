use crate::actions::{Sculpt, Sculpted};
use crate::target::Target;
use edit_mesh_types::{EditMesh, Topology, names};
use editor_api::WorldView;
use engine_api::ecs::{Entity, Resource};
use engine_api::{Task, Tasks};
use modeling_types::{MeshInSculpt, Modified, ModifiedMeshes, MoveDrawn, SculptLook};
use sculpt_types::{
    DrawnMask, DrawnSurface, SculptChange, SculptSurface, ShownMask, is_same_sculpture,
};
use std::sync::Arc;

/// Keeps the surface that the user sculpts, with what is drawn for it. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "sculpt.sculptor")]
pub struct Sculptor {
    /// The object, and the path of its mesh.
    followed: Option<(Entity, String)>,
    /// `None` until it was prepared in the background.
    clay: Option<Clay>,
    running: Option<Task<Clay>>,
    /// Whether the surface is the one of the object now.
    is_ready: bool,
}

/// A surface that is ready to be sculpted.
pub struct Clay {
    /// What it looks like, out of a stroke.
    pub mesh: Arc<EditMesh>,
    pub surface: SculptSurface,
    drawn: DrawnSurface,
    /// The meshes of the renderer.
    names: Vec<String>,
    /// The mask of each of them, or none if nothing is protected.
    masks: Arc<Vec<DrawnMask>>,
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
        let followed = Some((target.object, target.path.clone()));
        if self.followed != followed {
            *self = Self {
                followed,
                ..Self::default()
            };
        }
        if let Some(result) = self.running.as_ref().and_then(Task::take) {
            self.clay = result.ok();
            self.running = None;
        }
        self.is_ready = false;
        let Some(look) = world.resource::<MeshInSculpt>().map(|it| it.look.clone()) else {
            return (false, None);
        };
        let clay = self.clay.as_mut();
        let followed = clay.and_then(|clay| clay.follow(&look, &target.mesh));
        if followed.is_none() && self.running.is_none() {
            self.running = Clay::prepare(world, &look, target);
        }
        self.is_ready = followed.is_some();
        (self.is_ready, followed.flatten())
    }

    /// The surface as it was found last.
    pub fn clay(&mut self) -> Option<&mut Clay> {
        self.clay.as_mut()
    }

    /// The mask to draw over the object. `None` if nothing is protected, or if the surface is not what is drawn.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    pub fn shown_mask(&self, world: WorldView) -> Option<ShownMask> {
        let (object, _) = self.followed.as_ref()?;
        let clay = self.clay.as_ref()?;
        let drawn = world.resource::<MeshInSculpt>()?;
        let is_moving = matches!(drawn.look, SculptLook::Moving);
        let is_drawn = drawn.object == Some(*object) && (is_moving || is(&drawn.look, &clay.mesh));
        (is_drawn && !clay.masks.is_empty()).then(|| ShownMask {
            object: *object,
            meshes: clay.masks.clone(),
        })
    }

    /// What is around each element of a mesh, if it is the one of the surface.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn topology(&self, mesh: &Arc<EditMesh>) -> Option<Arc<Topology>> {
        let clay = self.clay.as_ref()?;
        Arc::ptr_eq(&clay.mesh, mesh).then(|| clay.surface.topology().clone())
    }

    /// Whether the surface is still being prepared.
    pub fn is_waiting(&self) -> bool {
        !self.is_ready
    }

    /// Forgets the surface, to start again from the mesh of the object. Returns what tells that nobody knows what is
    /// drawn.
    pub fn start_again(&mut self) -> MoveDrawn {
        self.clay = None;
        MoveDrawn::default()
    }

    /// Ends a stroke: the surface becomes a mesh. Returns it, or `None` if nothing changed.
    ///
    /// # Arguments
    ///
    /// * `action` - What makes the same stroke.
    pub fn keep(&mut self, action: &Sculpt) -> Option<Sculpted> {
        let clay = self.clay.as_mut()?;
        if is_same_sculpture(clay.surface.mesh(), &clay.mesh) {
            return None;
        }
        clay.surface.tidy_mask();
        let after = Arc::new(clay.surface.mesh().clone());
        let before = std::mem::replace(&mut clay.mesh, after.clone());
        Some(Sculpted {
            action: action.clone(),
            before,
            after,
        })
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
        let mut clay = Self {
            mesh: modified.mesh.clone(),
            drawn: DrawnSurface::new(&surface, &corners),
            names: modified.corners.keys().cloned().collect(),
            masks: Arc::default(),
            surface,
        };
        clay.redraw_mask(&[]);
        clay
    }

    /// Changes the mask that is drawn. The first time, all of it is new.
    ///
    /// # Arguments
    ///
    /// * `changed` - The vertices that changed.
    fn redraw_mask(&mut self, changed: &[u32]) {
        let Some(mask) = self.surface.mask() else {
            self.masks = Arc::default();
            return;
        };
        if self.masks.is_empty() {
            let masks = self.names.iter().cloned().zip(self.drawn.masks(mask));
            let masks = masks.map(|(name, values)| DrawnMask::new(name, &values));
            self.masks = Arc::new(masks.collect());
            return;
        }
        if changed.is_empty() {
            return;
        }
        let changes = self.drawn.redraw_mask(mask, changed);
        for (mask, changes) in Arc::make_mut(&mut self.masks).iter_mut().zip(changes) {
            mask.change(&changes);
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
        if !(is_drawn || was_drawn) || !self.mesh.is_moved_copy(mesh, &[names::MASK]) {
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
    /// * `changed` - What changed.
    /// * `look` - What is drawn then.
    pub fn moved(&mut self, changed: SculptChange, look: SculptLook) -> MoveDrawn {
        let [moved, masked] = [changed.moved, changed.masked].map(once);
        self.redraw_mask(&masked);
        let moves = self.drawn.redraw(&self.surface, &moved);
        MoveDrawn {
            meshes: self.names.iter().cloned().zip(moves).collect(),
            look,
        }
    }

    /// Becomes the mesh that it was out of a stroke. Returns what to move in what is drawn.
    pub fn take_back(&mut self) -> MoveDrawn {
        let changed = self.surface.move_to(&self.mesh);
        self.moved(changed, SculptLook::Mesh(self.mesh.clone()))
    }
}

/// Leaves out what is there several times.
///
/// # Arguments
///
/// * `vertices` - The vertices.
fn once(mut vertices: Vec<u32>) -> Vec<u32> {
    vertices.sort_unstable();
    vertices.dedup();
    vertices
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
