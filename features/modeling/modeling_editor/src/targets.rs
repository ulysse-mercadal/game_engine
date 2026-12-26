//! Finds what a movement stops on: the vertices, the edges and the faces that do not move.

use crate::magnet::{HeldPoint, Magnet};
use crate::pick::{Cage, Picker, REACH};
use crate::state::Edited;
use edit_mesh_types::{Domain, EditMesh, names};
use editor_api::WorldView;
use editor_api::egui::{Pos2, Rect};
use engine_api::Assets;
use engine_api::ecs::{ChildOf, Entity};
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_types::Gesture;
use scene_editor_types::{Projection, ancestors};
use scene_types::{GlobalTransform, Hidden, Mesh, MeshInstance};
use std::sync::Arc;

/// What a movement can stop on, and what it takes there. It is made when it starts, as nothing else moves
/// meanwhile.
pub struct Targets {
    still: Vec<Still>,
    /// The places of the vertices that move, in the world.
    moving: Vec<Vec3>,
    /// The last selected element, in the world.
    active: Option<Vec3>,
    /// What the movement stops on now.
    found: Option<Vec3>,
}

/// A mesh that does not move, or its part that does not.
struct Still {
    edited: Edited,
    cage: Cage,
    /// The corners of the box around it, in the world.
    corners: Vec<Vec3>,
}

/// How the user sees what is there.
#[derive(Clone, Copy)]
pub struct Sight<'a> {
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
    /// * `active` - Its last selected element, in the world.
    pub fn of_mesh(world: WorldView, edited: &Edited, active: Option<Vec3>) -> Self {
        let selection = Selection::of(&edited.mesh);
        let moving = selection.elements(Domain::Vertex);
        let moving = moving.map(|vertex| edited.mesh.position(vertex));
        let moving = moving.map(|place| edited.place.transform_point3(place));
        let rest = Edited {
            mesh: Arc::new(without_selected(&edited.mesh, &selection)),
            ..edited.clone()
        };
        let mut still = still_objects(world, |object| object == edited.object);
        still.extend(Still::new(rest));
        Self {
            moving: moving.collect(),
            still,
            active,
            found: None,
        }
    }

    /// For objects. What is below them moves too.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `objects` - The objects.
    /// * `active` - Where the last selected one is.
    pub fn of_objects(world: WorldView, objects: &[Entity], active: Vec3) -> Self {
        let places = |object: &Entity| {
            let edited = mesh_of(world, *object);
            let points = edited.map(|edited| {
                let points = edited.mesh.positions().iter();
                let points = points.map(|point| edited.place.transform_point3(*point));
                points.collect::<Vec<_>>()
            });
            points.unwrap_or_else(|| {
                let place = world.get::<GlobalTransform>(*object);
                place.map(|place| place.position()).into_iter().collect()
            })
        };
        let moves = |object: Entity| {
            let mut line = [object].into_iter().chain(ancestors(world, object));
            line.any(|it| objects.contains(&it))
        };
        Self {
            moving: objects.iter().flat_map(places).collect(),
            still: still_objects(world, moves),
            active: Some(active),
            found: None,
        }
    }

    /// Makes a movement end on what is under the mouse, if there is something.
    ///
    /// # Arguments
    ///
    /// * `gesture` - The movement, in the world.
    /// * `magnet` - What to look for.
    /// * `sight` - What the user sees.
    pub fn stop(&mut self, gesture: Gesture, magnet: &Magnet, sight: Sight) -> Gesture {
        self.found = match gesture.typed {
            Some(_) => None,
            None => self.under(magnet, sight),
        };
        let Some(found) = self.found else {
            return gesture;
        };
        let closest = || {
            let from = |place: &Vec3| place.distance_squared(found);
            let places = self.moving.iter().copied();
            places.min_by(|a, b| from(a).total_cmp(&from(b)))
        };
        let held = match magnet.held {
            HeldPoint::Closest => closest(),
            HeldPoint::Pivot => None,
            HeldPoint::Active => self.active,
        };
        Gesture {
            moved: found - held.unwrap_or(gesture.center),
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
        let near = near.map(|still| {
            let cage = &mut still.cage;
            Picker::new(cage, &still.edited, sight.projection, sight.sees_through)
        });
        let near: Vec<Picker> = near.collect();
        let ray = sight.projection.ray(sight.pointer);
        let depth = |place: &Vec3| (*place - ray.origin).dot(ray.direction);
        let wanted = [
            (Domain::Vertex, magnet.vertices),
            (Domain::Edge, magnet.edges),
            (Domain::Face, magnet.faces),
        ];
        let wanted = wanted.into_iter().filter(|(_, is_wanted)| *is_wanted);
        wanted.map(|(domain, _)| domain).find_map(|domain| {
            let found = near.iter();
            let found = found.filter_map(|picker| picker.point_at(domain, sight.pointer));
            let seen = found.filter(|place| near.iter().all(|it| it.shows(*place)));
            seen.min_by(|a, b| depth(a).total_cmp(&depth(b)))
        })
    }
}

impl Still {
    /// A mesh to stop on. `None` if it is empty.
    ///
    /// # Arguments
    ///
    /// * `edited` - The mesh.
    fn new(edited: Edited) -> Option<Self> {
        let places = edited.mesh.positions().iter().map(|place| [*place; 2]);
        let [low, high] =
            places.reduce(|[low, high], [place, _]| [low.min(place), high.max(place)])?;
        let corners = (0..8).map(|corner| {
            let end = |axis: usize| [low, high][corner >> axis & 1][axis];
            let corner = Vec3::new(end(0), end(1), end(2));
            edited.place.transform_point3(corner)
        });
        Some(Self {
            corners: corners.collect(),
            edited,
            cage: Cage::default(),
        })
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
    let meshes = still.filter_map(|object| mesh_of(world, object));
    meshes.filter_map(Still::new).collect()
}

/// The mesh of an object, even if it cannot be edited yet.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - The object.
fn mesh_of(world: WorldView, object: Entity) -> Option<Edited> {
    if let Some(edited) = Edited::of(world, object) {
        return Some(edited);
    }
    let instance = world.get::<MeshInstance>(object)?;
    let assets = world.resource::<Assets>()?;
    let mesh = assets.get::<Mesh>(&instance.mesh)?;
    let place = world.get::<GlobalTransform>(object)?.affine;
    place.inverse().is_finite().then(|| Edited {
        object,
        path: instance.mesh.clone(),
        mesh: Arc::new(EditMesh::from_triangles(mesh)),
        place,
    })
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
