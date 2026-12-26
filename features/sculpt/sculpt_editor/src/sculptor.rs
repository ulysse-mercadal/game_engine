use crate::fine_clay::FineClay;
use crate::target::Target;
use edit_mesh_types::{EditMesh, Topology, names};
use editor_api::WorldView;
use engine_api::ecs::{Entity, Resource};
use engine_api::{ResourceMap, Task, Tasks};
use glam::Vec3;
use mesh_detail_types::Detail;
use mesh_tools_types::Ray;
use modeling_types::{MeshInSculpt, Modified, ModifiedMeshes, MoveDrawn, SculptLook, Sculpture};
use scene_types::MeshChange;
use sculpt_types::{
    DabPlace, DrawnSource, DrawnSurface, DrawnValues, SculptChange, SculptHit, SculptStroke,
    SculptSurface, ShownGroups, ShownMask, group_color, is_same_sculpture,
};
use std::ops::Range;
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
    /// The last face that the user pointed at.
    pointed: Option<u32>,
}

/// A surface that is ready to be sculpted.
pub struct Clay {
    /// What it looks like, out of a stroke.
    pub sculpture: Sculpture,
    pub surface: SculptSurface,
    /// What the user sculpts in place of it, once a stroke changes the faces.
    fine: Option<FineClay>,
    drawn: DrawnSurface,
    /// The meshes of the renderer.
    names: Vec<String>,
    /// The mask of each of them, or none if nothing is protected.
    masks: Arc<Vec<DrawnValues<f32>>>,
    /// The colors of the groups of each of them, or none if no face is in a group.
    groups: Arc<Vec<DrawnValues<[u8; 4]>>>,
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
            let old = std::mem::replace(&mut self.clay, result.ok());
            let is_other =
                |clay: &Clay| !old.is_some_and(|old| has_same_faces(old.mesh(), clay.mesh()));
            if self.clay.as_ref().is_none_or(is_other) {
                self.pointed = None;
            }
            self.running = None;
        }
        self.is_ready = false;
        let Some(look) = world.resource::<MeshInSculpt>().map(|it| it.look.clone()) else {
            return (false, None);
        };
        let clay = self.clay.as_mut();
        let followed = clay.and_then(|clay| clay.follow(&look, &target.sculpture));
        if followed.is_none() && self.running.is_none() {
            let topology = self.clay.as_ref();
            let topology = topology.filter(|clay| has_same_faces(clay.mesh(), &target.mesh));
            let topology = topology.map(|clay| clay.surface.topology().clone());
            self.running = Clay::prepare(world, &look, target, topology);
        }
        self.is_ready = followed.is_some();
        (self.is_ready, followed.flatten())
    }

    /// The surface as it was found last.
    pub fn clay(&mut self) -> Option<&mut Clay> {
        self.clay.as_mut()
    }

    /// Adds what to draw over the object: what is protected, and the groups of faces. Nothing if the surface is not what
    /// is drawn.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `settings` - The ones of the view.
    pub fn show(&self, world: WorldView, settings: &mut ResourceMap) {
        let Some(((object, _), clay)) = self.followed.as_ref().zip(self.clay.as_ref()) else {
            return;
        };
        let object = *object;
        if !world
            .resource()
            .is_some_and(|drawn| clay.is_drawn(object, &drawn))
        {
            return;
        }
        let fine = clay.fine.as_ref();
        let masks = fine.map_or(&clay.masks, FineClay::masks);
        if !masks.is_empty() {
            let meshes = masks.clone();
            settings.insert(ShownMask { object, meshes });
        }
        let groups = fine.map_or(&clay.groups, FineClay::groups);
        if !groups.is_empty() {
            let meshes = groups.clone();
            settings.insert(ShownGroups { object, meshes });
        }
    }

    /// Remembers the face that the user points at.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    pub fn point(&mut self, face: u32) {
        self.pointed = Some(face);
    }

    /// The last face of an object that the user pointed at.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    pub fn pointed(&self, object: Entity) -> Option<u32> {
        let (followed, _) = self.followed.as_ref()?;
        self.pointed.filter(|_| *followed == object)
    }

    /// What is around each element of a mesh, if it is the one of the surface.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn topology(&self, mesh: &Arc<EditMesh>) -> Option<Arc<Topology>> {
        let clay = self.clay.as_ref()?;
        Arc::ptr_eq(clay.mesh(), mesh).then(|| clay.surface.topology().clone())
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

    /// Makes a mesh of the surface once the user moved it. Returns the mesh before and this one, or `None` if nothing
    /// changed or if it cannot be kept.
    pub fn keep(&mut self) -> Option<(Arc<EditMesh>, Sculpture)> {
        let clay = self.clay.as_mut()?;
        if let Some(fine) = &mut clay.fine {
            let after = Arc::new(fine.mesh());
            let has_new_faces = fine.surface.has_new_faces();
            if !has_new_faces && is_same_sculpture(&after, &clay.sculpture.mesh) {
                fine.made = Some(clay.sculpture.mesh.clone());
                return None;
            }
            fine.made = Some(after.clone());
            self.pointed = None;
            let after = clay.sculpture.with(after).ok()?;
            return Some((clay.sculpture.mesh.clone(), after));
        }
        if is_same_sculpture(clay.surface.mesh(), clay.mesh()) {
            return None;
        }
        clay.surface.tidy();
        let after = Arc::new(clay.surface.mesh().clone());
        let Ok(after) = clay.sculpture.with(after) else {
            self.clay = None;
            return None;
        };
        let before = std::mem::replace(&mut clay.sculpture, after.clone());
        Some((before.mesh, after))
    }
}

impl Clay {
    /// The mesh of the surface, out of a stroke.
    pub fn mesh(&self) -> &Arc<EditMesh> {
        &self.sculpture.mesh
    }

    /// Prepares the surface in the background. `None` while the mesh that is drawn is another one.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `look` - What is drawn.
    /// * `target` - What the user sculpts.
    /// * `topology` - What is around each element of the mesh, if it is known.
    fn prepare(
        world: WorldView,
        look: &SculptLook,
        target: &Target,
        topology: Option<Arc<Topology>>,
    ) -> Option<Task<Self>> {
        let modified = world.resource::<ModifiedMeshes>()?;
        let modified = modified.0.get(&target.object)?.clone();
        let is_ready = is(look, &target.mesh) && Arc::ptr_eq(&modified.mesh, &target.mesh);
        let tasks = world.resource::<Tasks>()?;
        is_ready.then(|| tasks.start(move || Self::new(&modified, topology)))
    }

    /// The surface of an object, that takes a while for a dense one.
    ///
    /// # Arguments
    ///
    /// * `modified` - What is drawn for it.
    /// * `topology` - What is around each element of its mesh, if it is known.
    fn new(modified: &Modified, topology: Option<Arc<Topology>>) -> Self {
        let topology = topology.unwrap_or_else(|| Arc::new(Topology::new(&modified.mesh)));
        let surface = SculptSurface::with_topology(&modified.mesh, topology);
        let sources = modified.corners.values().zip(modified.faces.values());
        let sources = sources.map(|(corners, faces)| DrawnSource { corners, faces });
        let sources: Vec<_> = sources.collect();
        let mut clay = Self {
            sculpture: Sculpture {
                recipe: modified.recipe.clone(),
                mesh: modified.mesh.clone(),
            },
            drawn: DrawnSurface::new(&surface, &sources),
            names: modified.corners.keys().cloned().collect(),
            masks: Arc::default(),
            groups: Arc::default(),
            fine: None,
            surface,
        };
        clay.redraw_mask(&[]);
        clay.redraw_groups(&[]);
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
            let masks = masks.map(|(name, values)| DrawnValues::new(name, &values));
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

    /// Changes the groups that are drawn. The first time, all of them are new.
    ///
    /// # Arguments
    ///
    /// * `changed` - The faces that changed.
    fn redraw_groups(&mut self, changed: &[u32]) {
        let Some(groups) = self.surface.groups() else {
            self.groups = Arc::default();
            return;
        };
        let color = |face: u32| group_color(groups[face as usize]);
        if self.groups.is_empty() {
            let groups = self.names.iter().cloned().zip(self.drawn.of_faces(color));
            let groups = groups.map(|(name, colors)| DrawnValues::new(name, &colors));
            self.groups = Arc::new(groups.collect());
            return;
        }
        if changed.is_empty() {
            return;
        }
        let changes = self.drawn.of_changed_faces(changed, color);
        for (groups, changes) in Arc::make_mut(&mut self.groups).iter_mut().zip(changes) {
            groups.change(&changes);
        }
    }

    /// Becomes another version of the same mesh, such as the one before a stroke that was undone. Returns what to move
    /// in what is drawn, if that is not up to date. `None` if this has to be prepared again, or to wait.
    ///
    /// # Arguments
    ///
    /// * `look` - What is drawn.
    /// * `sculpture` - The new version.
    fn follow(&mut self, look: &SculptLook, sculpture: &Sculpture) -> Option<Option<MoveDrawn>> {
        let mesh = &sculpture.mesh;
        if self.fine.is_some() {
            return None;
        }
        let is_drawn = is(look, mesh);
        if Arc::ptr_eq(self.mesh(), mesh) {
            self.sculpture = sculpture.clone();
            return is_drawn.then_some(None);
        }
        let was_drawn = is(look, self.mesh());
        if !(is_drawn || was_drawn) || !is_drawn_alike(self.mesh(), mesh) {
            return None;
        }
        self.sculpture = sculpture.clone();
        let moved = self.take_back();
        Some((!is_drawn).then_some(moved))
    }

    /// Whether the surface is what the renderer has for an object.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    /// * `drawn` - What the renderer has.
    fn is_drawn(&self, object: Entity, drawn: &MeshInSculpt) -> bool {
        let is_moving = matches!(drawn.look, SculptLook::Moving);
        let is_shown = is_moving || self.made().is_none();
        drawn.object == Some(object) && is_shown && (is_moving || is(&drawn.look, self.mesh()))
    }

    /// Moves what is drawn.
    ///
    /// # Arguments
    ///
    /// * `changed` - What changed.
    /// * `look` - What is drawn then.
    pub fn moved(&mut self, changed: SculptChange, look: SculptLook) -> MoveDrawn {
        let changed = [
            changed.moved,
            changed.colored,
            changed.masked,
            changed.grouped,
        ];
        let [moved, colored, masked, grouped] = changed.map(once);
        self.redraw_mask(&masked);
        self.redraw_groups(&grouped);
        let moves = self.drawn.redraw(&self.surface, &moved);
        let moves = moves.into_iter().map(MeshChange::Moves);
        let mut meshes: Vec<_> = self.names.iter().cloned().zip(moves).collect();
        if !colored.is_empty() {
            let colors = self.drawn.recolor(&self.surface, &colored);
            let colors = colors.into_iter().map(MeshChange::Colors);
            meshes.extend(self.names.iter().cloned().zip(colors));
        }
        MoveDrawn { meshes, look }
    }

    /// Lets a stroke change the faces from now on. The surface has to be prepared again after it. Returns what to draw
    /// instead, or `None` if nothing is drawn for the object.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `object` - What the user sculpts.
    pub fn refine(&mut self, world: WorldView, object: Entity) -> Option<MoveDrawn> {
        let (fine, drawn) = FineClay::new(&self.surface, world, object)?;
        self.fine = Some(fine);
        Some(drawn)
    }

    /// Whether a stroke changes its faces, or did so.
    pub fn is_fine(&self) -> bool {
        self.fine.is_some()
    }

    /// What a stroke that could change its faces made, once it is over. The surface then has to be prepared again.
    pub fn made(&self) -> Option<&Arc<EditMesh>> {
        self.fine.as_ref()?.made.as_ref()
    }

    /// The first place that a ray meets, on either side. `None` if it meets nothing.
    ///
    /// # Arguments
    ///
    /// * `ray` - The ray.
    /// * `distances` - The distances to look at.
    pub fn hit(&self, ray: Ray, distances: Range<f32>) -> Option<SculptHit> {
        match &self.fine {
            Some(fine) => fine.surface.hit(ray, distances),
            None => self.surface.hit(ray, distances),
        }
    }

    /// The lowest and the highest corner of a box around what is visible.
    pub fn limits(&self) -> [Vec3; 2] {
        match &self.fine {
            Some(fine) => fine.surface.limits(),
            None => self.surface.limits(),
        }
    }

    /// Touches the surface. Returns what changed, but for a stroke that changes the faces.
    ///
    /// # Arguments
    ///
    /// * `stroke` - What the user does.
    /// * `place` - Where the brush is.
    /// * `detail` - How large the triangles have to be, for a stroke that changes them.
    pub fn touch(
        &mut self,
        stroke: &mut SculptStroke,
        place: DabPlace,
        detail: Option<Detail>,
    ) -> SculptChange {
        let Some((fine, detail)) = self.fine.as_mut().zip(detail) else {
            return stroke.touch(&mut self.surface, place);
        };
        fine.touch(stroke, &self.surface, place, &detail);
        SculptChange::default()
    }

    /// Does what is left once the user releases the brush. Returns the same as [`touch`](Self::touch).
    ///
    /// # Arguments
    ///
    /// * `stroke` - What the user did.
    /// * `detail` - How large the triangles have to be, for a stroke that changes them.
    pub fn end(&mut self, stroke: &mut SculptStroke, detail: Option<Detail>) -> SculptChange {
        let Some((fine, detail)) = self.fine.as_mut().zip(detail) else {
            return stroke.end(&mut self.surface);
        };
        fine.end(stroke, &self.surface, &detail);
        SculptChange::default()
    }

    /// What to draw since the last time, for a stroke that changes the faces. `None` if there is nothing.
    pub fn redraw_fine(&mut self) -> Option<MoveDrawn> {
        self.fine.as_mut()?.redraw()
    }

    /// Becomes the mesh that it was out of a stroke. Returns what to move in what is drawn.
    pub fn take_back(&mut self) -> MoveDrawn {
        let changed = self.surface.move_to(&self.sculpture.mesh);
        self.moved(changed, SculptLook::Mesh(self.sculpture.clone()))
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

/// Whether two versions of a mesh have the same faces, even if some are put away in one of them.
///
/// # Arguments
///
/// * `a` - A version.
/// * `b` - The other one.
fn has_same_faces(a: &EditMesh, b: &EditMesh) -> bool {
    a.is_moved_copy(b, &[names::MASK, names::GROUP, names::HIDDEN, names::COLOR])
}

/// Whether two versions of a mesh are drawn with the same vertices, that only have other places or colors.
///
/// # Arguments
///
/// * `a` - A version.
/// * `b` - The other one.
fn is_drawn_alike(a: &EditMesh, b: &EditMesh) -> bool {
    let [a_by_corner, b_by_corner] = [a, b].map(|mesh| mesh.paint().map(|it| it.is_by_corner()));
    a_by_corner.unwrap_or_default() == b_by_corner.unwrap_or_default()
        && a.is_moved_copy(b, &[names::MASK, names::GROUP, names::COLOR])
}

/// Whether what is drawn is a mesh.
///
/// # Arguments
///
/// * `look` - What is drawn.
/// * `mesh` - The mesh.
fn is(look: &SculptLook, mesh: &Arc<EditMesh>) -> bool {
    matches!(look, SculptLook::Mesh(drawn) if Arc::ptr_eq(&drawn.mesh, mesh))
}
