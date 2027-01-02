//! Extrudes the selection several times.

use crate::common::{membership, selected, with_selection};
use crate::cut::cut_edges;
use crate::duplicate::copy_selected;
use crate::extrude::{Extrude, Pulled, pull, turned_along};
use crate::patchwork::Patchwork;
use crate::transform::turn;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST, MeshBuilder, Topology};
use engine_api::ecs::Component;
use glam::{Affine3A, Mat3, Vec3};
use mesh_tools_types::{Selection, keep_faces, rebuild};
use modeling_types::{Gesture, Operation, OperationError};
use std::collections::HashSet;
use std::f32::consts::{FRAC_PI_2, TAU};

const MOST_STEPS: u32 = 1000;
/// How close to the axis a vertex does not turn, in meters.
const CLOSE: f32 = 1e-5;
/// The turn that tells where a vertex starts to go, in radians.
const SMALL_TURN: f32 = 0.1;

/// Extrudes the selection several times, by the same distance each time.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.extrude_repeat")]
pub struct ExtrudeRepeat {
    /// How many times.
    pub steps: u32,
    /// How far it goes each time, in meters.
    pub offset: Vec3,
}

impl Default for ExtrudeRepeat {
    fn default() -> Self {
        Self {
            steps: 3,
            offset: Vec3::ZERO,
        }
    }
}

impl Operation for ExtrudeRepeat {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        let one = Extrude::default().follow(mesh, gesture);
        let steps = self.steps.saturating_add_signed(gesture.scrolled);
        Self {
            steps: steps.clamp(1, MOST_STEPS),
            offset: one.offset,
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let path = Path {
            steps: self.steps.clamp(1, MOST_STEPS),
            is_closed: false,
            place: |step, place| place + self.offset * step as f32,
            stays: |_| false,
            motion: |_| self.offset,
        };
        path.sweep(mesh)
    }
}

/// Extrudes the selection several times around an axis, or copies it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.spin")]
pub struct Spin {
    /// How many times it is extruded or copied.
    pub steps: u32,
    /// Makes a copy at each step, which nothing links to the others.
    pub copies: bool,
    /// How far it turns in the end, in radians. The end of a full turn is linked to the start.
    pub angle: f32,
    /// The direction that it turns around.
    pub axis: Vec3,
    /// A point of the axis, in the mesh.
    pub center: Vec3,
    /// How far it goes along the axis for each full turn, in meters, as a screw does.
    pub height: f32,
    /// How the object stretches the mesh, for a circle to be round in the world. Each line is where an
    /// axis of the mesh goes.
    pub stretch: Option<Mat3>,
}

impl Default for Spin {
    fn default() -> Self {
        Self {
            steps: 12,
            copies: false,
            angle: FRAC_PI_2,
            axis: Vec3::Y,
            center: Vec3::ZERO,
            height: 0.0,
            stretch: None,
        }
    }
}

impl Operation for Spin {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        let (axis, angle) = gesture.turn();
        Self {
            angle,
            axis,
            center: gesture.center,
            stretch: gesture.stretch(),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let axis = self.axis.normalize_or(Vec3::Y);
        let steps = self.steps.clamp(1, MOST_STEPS);
        let angle = |step: u32| self.angle * step as f32 / steps as f32;
        let places = (0..=steps).map(|step| {
            let turn = turn(axis, angle(step), self.stretch);
            let raised = axis * self.height * angle(step) / TAU;
            Affine3A::from_mat3_translation(turn, self.center - turn * self.center + raised)
        });
        let places: Vec<_> = places.collect();
        let ahead = turn(axis, SMALL_TURN, self.stretch) - turn(axis, -SMALL_TURN, self.stretch);
        let raised = axis * self.height * 2.0 * SMALL_TURN.sin() / TAU;
        let has_height = self.height != 0.0;
        let is_full = !has_height && (self.angle.abs() - TAU).abs() < 1e-4;
        let path = Path {
            steps,
            is_closed: is_full && steps > 2,
            place: |step, place| places[step as usize].transform_point3(place),
            stays: |place: Vec3| {
                let from_axis = (place - self.center).cross(axis);
                !has_height && from_axis.length() < CLOSE
            },
            motion: |place| (ahead * (place - self.center) + raised) * self.angle.signum(),
        };
        let last = places.len() - usize::from(is_full);
        match self.copies {
            true => copies(mesh, &places[1..last]),
            false => path.sweep(mesh),
        }
    }
}

/// Copies the selection of a mesh. The last copy is selected. Nothing changes without any place.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `places` - What moves and turns each copy.
///
/// # Errors
///
/// Fails if nothing is selected, or if there would be too many elements.
fn copies(mesh: &EditMesh, places: &[Affine3A]) -> Result<EditMesh, OperationError> {
    let selection = selected(mesh)?;
    if places.is_empty() {
        return Ok(mesh.clone());
    }
    let vertices = selection.elements(Domain::Vertex).count();
    if vertices.saturating_mul(places.len()) > LARGEST {
        return Err(OperationError::too_large());
    }
    let mut builder = MeshBuilder::new(mesh);
    builder.copy_all(|position| position);
    for place in places {
        copy_selected(&mut builder, &selection, *place);
    }
    let first = (builder.vertex_count() - vertices) as u32;
    let mesh = builder.finish();
    let selection = Selection::of_vertices(&mesh, |vertex| vertex >= first);
    Ok(with_selection(mesh, &selection))
}

/// Where a selection goes when it is extruded several times.
struct Path<P, S, M> {
    /// How many times it is extruded.
    steps: u32,
    /// Whether the end is the start.
    is_closed: bool,
    /// Gives where a vertex is after some steps, from where it starts.
    place: P,
    /// Tells whether a vertex never moves, from where it is.
    stays: S,
    /// Gives where a point starts to go, from where it is. Only the direction and the lengths compared to each other count.
    motion: M,
}

impl<P: Fn(u32, Vec3) -> Vec3, S: Fn(Vec3) -> bool, M: Fn(Vec3) -> Vec3> Path<P, S, M> {
    /// Extrudes the selection of a mesh along the path: it is extruded once, then the edges that go
    /// from the start to the end are cut at each step.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    ///
    /// # Errors
    ///
    /// Fails if nothing is selected, or if there would be too many elements.
    fn sweep(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let vertices = selection.elements(Domain::Vertex).count();
        if vertices.saturating_mul(self.steps as usize) > LARGEST {
            return Err(OperationError::too_large());
        }
        let motion = |face| (self.motion)(mesh.face_center(face));
        let mesh = turned_along(mesh, &selection, motion);
        let Pulled { mesh, ends } = pull(&mesh, Vec3::ZERO)?;
        let start = match self.is_closed {
            true => {
                let is_end = membership(mesh.count(Domain::Face), ends);
                keep_faces(&mesh, |face| !is_end[face as usize])
            }
            false => mesh,
        };
        let is_end = Selection::of(&start).vertices;
        let links = start.edges().iter();
        let links = links.map(|[a, b]| is_end[*a as usize] != is_end[*b as usize]);
        let links: Vec<_> = links.collect();
        let part = |_, cut: u32| (cut + 1) as f32 / self.steps as f32;
        let cut = cut_edges(&start, &links, self.steps - 1, part)?;
        let ends = start.edges().iter().zip(links);
        let ends = ends.filter_map(|(ends, is_link)| is_link.then_some(*ends));
        Ok(self.placed(cut.mesh, &is_end, ends))
    }

    /// Moves each step to its place, and merges what never moves.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh with all the steps. The vertices of the cuts come last, edge by edge.
    /// * `is_end` - Whether each vertex is at the end. The ones of the cuts are left out.
    /// * `links` - The edges that were cut, as their ends.
    fn placed(
        &self,
        mut mesh: EditMesh,
        is_end: &[bool],
        links: impl Iterator<Item = [u32; 2]>,
    ) -> EditMesh {
        let mut same: Vec<_> = (0..mesh.count(Domain::Vertex) as u32).collect();
        let positions = mesh.positions_mut();
        for (place, _) in positions
            .iter_mut()
            .zip(is_end)
            .filter(|(_, is_end)| **is_end)
        {
            *place = (self.place)(self.steps, *place);
        }
        let mut cut = is_end.len();
        for ends in links {
            let is_backwards = is_end[ends[0] as usize];
            let [start, end] = if is_backwards {
                [ends[1], ends[0]]
            } else {
                ends
            };
            let place = positions[start as usize];
            let stays = (self.stays)(place);
            for index in 1..self.steps {
                let step = if is_backwards {
                    self.steps - index
                } else {
                    index
                };
                positions[cut] = (self.place)(step, place);
                same[cut] = if stays { start } else { cut as u32 };
                cut += 1;
            }
            if stays || self.is_closed {
                same[end as usize] = start;
            }
        }
        merged(&mesh, &same, is_end)
    }
}

/// Merges vertices, and selects the end of the extrusion.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `same` - The vertex that each one becomes. It becomes itself.
/// * `is_end` - Whether each of the first vertices is at the end.
fn merged(mesh: &EditMesh, same: &[u32], is_end: &[bool]) -> EditMesh {
    let mut builder = MeshBuilder::new(mesh);
    let new = (0..).zip(same).map(|(vertex, same)| {
        let is_kept = vertex == *same;
        is_kept.then(|| builder.copy_vertex(vertex))
    });
    let new: Vec<_> = new.collect();
    let new_of = |vertex: u32| new[same[vertex as usize] as usize];
    let ends = (0..).zip(is_end).filter(|(_, is_end)| **is_end);
    let ends = ends.filter_map(|(vertex, _)| new_of(vertex));
    let is_selected = membership(builder.vertex_count(), ends);
    let merged = rebuild(builder, new_of, |_| true).finish();
    let result = without_bare_edges(mesh, &merged, new_of);
    let selection = Selection::of_vertices(&result, |vertex| is_selected[vertex as usize]);
    with_selection(result, &selection)
}

/// Takes away the edges that lost all their faces.
///
/// # Arguments
///
/// * `before` - The mesh as it was.
/// * `after` - The mesh.
/// * `new_of` - Gives the number in `after` of a vertex of `before`.
fn without_bare_edges(
    before: &EditMesh,
    after: &EditMesh,
    new_of: impl Fn(u32) -> Option<u32>,
) -> EditMesh {
    let topology = Topology::new(after);
    let edges = (0..).zip(after.edges());
    let bare = edges.filter(|(edge, _)| topology.edge_corners(*edge).is_empty());
    let bare: HashSet<_> = bare.map(|(_, ends)| *ends).collect();
    let mut patchwork = Patchwork::new(after);
    if bare.is_empty() {
        return after.clone();
    }
    let sides = before
        .faces()
        .flat_map(|face| face.edges().collect::<Vec<_>>());
    for side in sides {
        if let [Some(a), Some(b)] = before.edges()[side as usize].map(&new_of) {
            let ends = [a.min(b), a.max(b)];
            if bare.contains(&ends) {
                patchwork.remove_edge(ends);
            }
        }
    }
    patchwork.finish()
}
