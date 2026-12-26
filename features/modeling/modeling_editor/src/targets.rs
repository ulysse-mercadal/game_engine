//! Finds what a movement stops on: the vertices, the edges and the faces that are not selected.

use crate::magnet::{HeldPoint, Magnet};
use crate::pick::{Cage, Picker, REACH};
use crate::state::{Edited, stored};
use edit_mesh_types::{Domain, EditMesh, EditableMesh, names};
use editor_api::WorldView;
use editor_api::egui::{Pos2, Rect};
use engine_api::Assets;
use engine_api::ecs::{ChildOf, Entity};
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::Carried;
use modeling_types::{Gesture, ModifiedMeshes};
use scene_editor_types::Projection;
use scene_types::{GlobalTransform, Hidden, Mesh, MeshInstance};
use std::collections::HashMap;
use std::sync::Arc;

/// A vertex that is this close to another one is already on it, in meters.
const SAME_PLACE: f32 = 1e-5;

/// What a movement can stop on, and what it takes there. Vertices that only follow the selection, because of
/// the spread or of the symmetry, count where they were.
pub struct Targets {
    still: Vec<Still>,
    /// The meshes that cannot be edited yet, by file, once the mouse was over them.
    drawn: HashMap<String, Arc<EditMesh>>,
    held: Held,
    /// What was under the mouse the last time, with where the mouse was and what was looked for.
    last: Option<(Pos2, Magnet, Option<Vec3>)>,
    /// What the movement stops on now.
    found: Option<Vec3>,
}

/// What can go on the point that is found, in the world, before the movement.
pub struct Held {
    /// The vertices that move.
    pub vertices: Vec<Vec3>,
    /// The point that things turn around.
    pub pivot: Vec3,
    /// The last selected element, if there is one.
    pub active: Option<Vec3>,
}

/// A mesh that does not move, or its part that does not.
struct Still {
    object: Entity,
    place: Affine3A,
    shape: Shape,
    cage: Cage,
    /// The corners of the box around it, in the world.
    corners: Vec<Vec3>,
}

enum Shape {
    /// Everything of it can be found, even what is hidden to edit it.
    Whole(Arc<EditMesh>),
    /// The file of a mesh that cannot be edited yet.
    Drawn(String),
    Ready(Edited),
}

/// How the user sees what is there.
#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub world: WorldView<'a>,
    pub projection: &'a Projection,
    /// Whether what is behind a mesh can be found.
    pub sees_through: bool,
    /// Where the mouse is.
    pub pointer: Pos2,
}

impl Targets {
    /// For what is selected in a mesh.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `edited` - The mesh.
    /// * `carried` - What the movement does with the selection.
    /// * `pivot` - The point that things turn around, in the world.
    /// * `active` - Its last selected element, in the world.
    pub fn of_mesh(
        world: WorldView,
        edited: &Edited,
        carried: Carried,
        pivot: Vec3,
        active: Option<Vec3>,
    ) -> Self {
        let mesh = &edited.mesh;
        let selection = Selection::of(mesh);
        let vertices = selection.elements(Domain::Vertex);
        let vertices = vertices.map(|it| edited.place.transform_point3(mesh.position(it)));
        let held = Held {
            vertices: vertices.collect(),
            pivot,
            active,
        };
        let rest = match carried {
            Carried::Selection => Arc::new(without_selected(mesh, &selection)),
            Carried::Copy => mesh.clone(),
        };
        let bounds = bounds(rest.positions());
        let rest = Edited {
            mesh: rest,
            ..edited.clone()
        };
        let changes = |object: Entity| {
            let shown = world.get::<EditableMesh>(object);
            shown.is_some_and(|shown| shown.path == edited.path)
        };
        let mut still = still_objects(world, changes);
        let (object, place) = (edited.object, edited.place);
        still.extend(bounds.map(|ends| Still::new(object, place, Shape::Ready(rest), ends)));
        Self::new(still, held)
    }

    /// For objects.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `objects` - The objects with [what is below them](with_children), where they were at the start.
    /// * `pivot` - The point that things turn around, in the world.
    /// * `active` - Where the last selected one was.
    pub fn of_objects(
        world: WorldView,
        objects: &HashMap<Entity, Affine3A>,
        pivot: Vec3,
        active: Vec3,
    ) -> Self {
        let vertices = objects.iter().flat_map(|(object, place)| {
            let points = points_of(world, *object).into_iter();
            points.map(|point| place.transform_point3(point))
        });
        let mut vertices: Vec<_> = vertices.collect();
        if vertices.is_empty() {
            vertices = objects.values().map(|it| it.translation.into()).collect();
        }
        let held = Held {
            vertices,
            pivot,
            active: Some(active),
        };
        Self::new(still_objects(world, |it| objects.contains_key(&it)), held)
    }

    /// Nothing is found yet.
    ///
    /// # Arguments
    ///
    /// * `still` - What can be found.
    /// * `held` - What goes there.
    fn new(still: Vec<Still>, held: Held) -> Self {
        Self {
            still,
            drawn: HashMap::new(),
            held,
            last: None,
            found: None,
        }
    }

    /// Follows the mouse again, until the magnet is back.
    pub fn let_go(&mut self) {
        self.found = None;
    }

    /// Makes a movement end on what is under the mouse, if there is something.
    ///
    /// # Arguments
    ///
    /// * `gesture` - The movement, in the world.
    /// * `magnet` - What to look for.
    /// * `sight` - What the user sees.
    pub fn stop(&mut self, gesture: Gesture, magnet: &Magnet, sight: Sight) -> Gesture {
        if gesture.typed.is_some() {
            self.found = None;
            return gesture;
        }
        let known = self
            .last
            .filter(|(pointer, wanted, _)| *pointer == sight.pointer && wanted == magnet);
        if known.is_none() {
            self.found = self.under(magnet, sight);
            self.last = Some((sight.pointer, *magnet, self.found));
        } else if let Some((.., found)) = known {
            self.found = found;
        }
        let Some(found) = self.found else {
            return gesture;
        };
        Gesture {
            moved: found - self.held.point(magnet.held, found),
            is_exact: true,
            ..gesture
        }
    }

    /// What the movement stops on, in the world. `None` if it follows the mouse.
    pub fn found(&self) -> Option<Vec3> {
        self.found
    }

    /// The point under the mouse that the user sees: a vertex first, then an edge, then a face.
    ///
    /// # Arguments
    ///
    /// * `magnet` - What to look for.
    /// * `sight` - What the user sees.
    fn under(&mut self, magnet: &Magnet, sight: Sight) -> Option<Vec3> {
        let near = self.still.iter_mut();
        let near = near.filter(|still| still.is_near(sight));
        let mut near: Vec<_> = near.collect();
        let known = &mut self.drawn;
        near.retain_mut(|still| still.prepare(sight.world, known));
        let pickers = near.iter_mut().filter_map(|still| still.picker(sight));
        let pickers: Vec<Picker> = pickers.collect();
        let wanted = [
            (Domain::Vertex, magnet.vertices),
            (Domain::Edge, magnet.edges),
            (Domain::Face, magnet.faces),
        ];
        let wanted = wanted.into_iter().filter(|(_, is_wanted)| *is_wanted);
        wanted.map(|(domain, _)| domain).find_map(|domain| {
            let found = pickers.iter();
            let found = found.filter_map(|picker| picker.point_at(domain, sight.pointer));
            let seen = found.filter(|place| pickers.iter().all(|it| it.shows(*place)));
            let from = |place: &Vec3| sight.distance(domain, *place);
            seen.min_by(|a, b| from(a).total_cmp(&from(b)))
        })
    }
}

impl Held {
    /// The point that goes on what is found, before the movement.
    ///
    /// # Arguments
    ///
    /// * `held` - Which one.
    /// * `found` - What is found. A vertex that is there already only counts if there is no other: a copy that
    ///   is still on its original goes on another vertex of it.
    fn point(&self, held: HeldPoint, found: Vec3) -> Vec3 {
        match held {
            HeldPoint::Closest => {
                let from = |place: &Vec3| match place.distance(found) {
                    distance if distance < SAME_PLACE => f32::MAX,
                    distance => distance,
                };
                let places = self.vertices.iter().copied();
                let closest = places.min_by(|a, b| from(a).total_cmp(&from(b)));
                closest.unwrap_or(self.pivot)
            }
            HeldPoint::Pivot => self.pivot,
            HeldPoint::Active => self.active.unwrap_or(self.pivot),
        }
    }
}

impl Sight<'_> {
    /// How far what is found is, to choose among several: from the mouse, or from the user for faces, as the
    /// mouse is right on each of them.
    ///
    /// # Arguments
    ///
    /// * `domain` - The kind of what is found.
    /// * `place` - Where it is, in the world.
    fn distance(&self, domain: Domain, place: Vec3) -> f32 {
        if domain == Domain::Face {
            let ray = self.projection.ray(self.pointer);
            return (place - ray.origin).dot(ray.direction);
        }
        let point = self.projection.point(place);
        point.map_or(f32::MAX, |point| point.distance(self.pointer))
    }
}

impl Still {
    /// A mesh to stop on.
    ///
    /// # Arguments
    ///
    /// * `object` - The object that has it.
    /// * `place` - Where the object is.
    /// * `shape` - The mesh.
    /// * `ends` - The ends of the box around it, from the object.
    fn new(object: Entity, place: Affine3A, shape: Shape, ends: [Vec3; 2]) -> Self {
        let corners = (0..8).map(|corner| {
            let end = |axis: usize| ends[corner >> axis & 1][axis];
            place.transform_point3(Vec3::new(end(0), end(1), end(2)))
        });
        Self {
            object,
            place,
            shape,
            cage: Cage::default(),
            corners: corners.collect(),
        }
    }

    /// Whether the mouse can be over it. It can if a part of it is behind the user.
    ///
    /// # Arguments
    ///
    /// * `sight` - What the user sees.
    fn is_near(&self, sight: Sight) -> bool {
        let corners = self.corners.iter();
        let corners: Option<Vec<Pos2>> = corners
            .map(|corner| sight.projection.point(*corner))
            .collect();
        corners.is_none_or(|corners| {
            let around = Rect::from_points(&corners).expand(REACH);
            around.contains(sight.pointer)
        })
    }

    /// Makes the mesh ready the first time that the mouse is over it. Returns whether there is one.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `known` - The meshes that are ready already, by file.
    fn prepare(&mut self, world: WorldView, known: &mut HashMap<String, Arc<EditMesh>>) -> bool {
        let mesh = match &self.shape {
            Shape::Ready(_) => return true,
            Shape::Whole(mesh) => Some(with_everything(mesh)),
            Shape::Drawn(path) => known.get(path).cloned().or_else(|| {
                let assets = world.resource::<Assets>()?;
                let mesh = EditMesh::from_triangles(&*assets.get::<Mesh>(path)?);
                Some(known.entry(path.clone()).or_insert(Arc::new(mesh)).clone())
            }),
        };
        let Some(mesh) = mesh else {
            return false;
        };
        self.shape = Shape::Ready(Edited {
            object: self.object,
            path: String::new(),
            mesh,
            place: self.place,
        });
        true
    }

    /// What finds the elements of the mesh. `None` if it is not ready.
    ///
    /// # Arguments
    ///
    /// * `sight` - What the user sees.
    fn picker<'a>(&'a mut self, sight: Sight<'a>) -> Option<Picker<'a>> {
        let Shape::Ready(edited) = &self.shape else {
            return None;
        };
        let (projection, sees_through) = (sight.projection, sight.sees_through);
        Some(Picker::new(
            &mut self.cage,
            edited,
            projection,
            sees_through,
        ))
    }
}

/// Objects with everything below them, and where they all are in the world.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `objects` - The objects.
pub fn with_children(
    world: WorldView,
    objects: impl Iterator<Item = Entity>,
) -> HashMap<Entity, Affine3A> {
    let mut found = HashMap::new();
    let mut waiting: Vec<_> = objects.collect();
    while let Some(object) = waiting.pop() {
        if let Some(place) = world.get::<GlobalTransform>(object) {
            found.insert(object, place.affine);
        }
        waiting.extend_from_slice(world.sources::<ChildOf>(object));
    }
    found
}

/// The meshes of the objects that the user sees and that do not move.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `moves` - Whether an object moves.
fn still_objects(world: WorldView, moves: impl Fn(Entity) -> bool) -> Vec<Still> {
    let hidden = Hidden::spread(&world.query(), |it| world.sources::<ChildOf>(it));
    let still = world
        .entities()
        .filter(|object| !hidden.contains(object) && world.is_active(*object) && !moves(*object));
    let still = still.filter_map(|object| {
        let place = world.get::<GlobalTransform>(object)?.affine;
        let (shape, ends) = match shown(world, object) {
            Some(mesh) => {
                let ends = bounds(mesh.positions())?;
                (Shape::Whole(mesh), ends)
            }
            None => {
                let path = world.get::<MeshInstance>(object)?.mesh.clone();
                let assets = world.resource::<Assets>()?;
                let ends = assets.get::<Mesh>(&path)?.bounds()?;
                (Shape::Drawn(path), ends)
            }
        };
        let can_be_found = place.inverse().is_finite();
        can_be_found.then(|| Still::new(object, place, shape, ends))
    });
    still.collect()
}

/// The mesh of an object that can be edited, once its modifiers changed it. `None` if it has none.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - The object.
fn shown(world: WorldView, object: Entity) -> Option<Arc<EditMesh>> {
    let path = world.get::<EditableMesh>(object)?.path.clone();
    let modified = world.resource::<ModifiedMeshes>();
    let modified = modified.and_then(|meshes| Some(meshes.0.get(&object)?.mesh.clone()));
    modified.or_else(|| stored(world, &path))
}

/// The vertices of an object, from its place. None if it has no mesh.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - The object.
fn points_of(world: WorldView, object: Entity) -> Vec<Vec3> {
    if let Some(mesh) = shown(world, object) {
        return mesh.positions().to_vec();
    }
    let instance = world.get::<MeshInstance>(object);
    let assets = world.resource::<Assets>();
    let mesh = instance.zip(assets.as_ref());
    let mesh = mesh.and_then(|(instance, assets)| assets.get::<Mesh>(&instance.mesh));
    let vertices = mesh.map(|mesh| {
        mesh.vertices()
            .iter()
            .map(|it| it.position.into())
            .collect()
    });
    vertices.unwrap_or_default()
}

/// The ends of the box around some points. `None` if there is none.
///
/// # Arguments
///
/// * `points` - The points.
fn bounds(points: &[Vec3]) -> Option<[Vec3; 2]> {
    let ends = points.iter().map(|point| [*point; 2]);
    ends.reduce(|[low, high], [point, _]| [low.min(point), high.max(point)])
}

/// The mesh with what the user hid to edit it, which is still there for the other objects.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn with_everything(mesh: &Arc<EditMesh>) -> Arc<EditMesh> {
    let domains = [Domain::Vertex, Domain::Edge, Domain::Face];
    let hides = |domain: &Domain| mesh.values::<bool>(*domain, names::HIDDEN).is_some();
    if !domains.iter().any(hides) {
        return mesh.clone();
    }
    let mut whole = EditMesh::clone(mesh);
    for domain in domains {
        whole.remove_values(domain, names::HIDDEN);
    }
    Arc::new(whole)
}

/// A mesh where everything that moves with the selection is hidden, for nothing to stop on it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected in it.
fn without_selected(mesh: &EditMesh, selection: &Selection) -> EditMesh {
    let moves = |vertex: &u32| selection.vertices[*vertex as usize];
    let edges = mesh.edges().iter().map(|ends| ends.iter().any(moves));
    let edges: Vec<bool> = edges.collect();
    let faces = mesh
        .faces()
        .map(|face| face.vertices().any(|it| moves(&it)));
    let faces: Vec<bool> = faces.collect();
    let mut rest = mesh.clone();
    let moving = [
        (Domain::Vertex, &selection.vertices),
        (Domain::Edge, &edges),
        (Domain::Face, &faces),
    ];
    for (domain, moving) in moving {
        let hidden = rest.values_mut::<bool>(domain, names::HIDDEN).iter_mut();
        for (is_hidden, moves) in hidden.zip(moving) {
            *is_hidden |= *moves;
        }
    }
    rest
}
