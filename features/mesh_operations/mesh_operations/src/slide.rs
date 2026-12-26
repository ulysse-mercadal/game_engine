//! Moves edges and vertices along the edges around them, so that the surface keeps its shape.

mod glide;
mod rails;

use crate::common::{selected, with_selection};
use crate::into_face::along_edge;
use crate::loops::chains;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use glide::{Glide, glided};
use mesh_tools_types::Selection;
use modeling_types::{Gesture, Operation, OperationError};
use rails::{Rail, Rails, all_rails};

/// Slides the selected edges along those that they meet, to one side or to the other.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.slide_edges")]
pub struct SlideEdges {
    /// From -1 to 1: how close they come to the next edges on one side, or on the other one.
    pub slide: f32,
    /// Gives to the edges the shape of the next ones on one side: they are all as far from them.
    pub is_even: bool,
    /// Takes the shape on the other side.
    pub is_flipped: bool,
}

impl Operation for SlideEdges {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        let rails = rails_of(mesh).unwrap_or_default().into_iter();
        let rails = rails.filter(Rails::can_move);
        let away = |rails: &Rails| gesture.from_start(mesh.position(rails.vertex()));
        let held = rails.min_by(|a, b| away(a).total_cmp(&away(b)));
        let slide = held.map_or(0.0, |rails| {
            let [one, other] = [0, 1].map(|side| gesture.share_of(rails.way(side)));
            if one >= other { one.max(0.0) } else { -other }
        });
        Self {
            slide: gesture.typed.unwrap_or(slide).clamp(-1.0, 1.0),
            ..*self
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let slide = finite(self.slide)?.clamp(-1.0, 1.0);
        let rails = rails_of(mesh)?;
        let glides: Vec<_> = match self.is_even {
            true => even(&rails, slide, usize::from(self.is_flipped)),
            false => rails.iter().map(|it| it.at(slide)).collect(),
        };
        Ok(glided(mesh, &Topology::new(mesh), &glides))
    }
}

/// Slides each selected vertex along one of its edges, the one that goes the most in a direction.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.slide_vertices")]
pub struct SlideVertices {
    /// How far to go on this edge: 1 is its other end.
    pub slide: f32,
    /// The direction, in the mesh.
    pub direction: Vec3,
    /// Vertices stop at the ends of the edge.
    pub stays_on_edge: bool,
}

impl Default for SlideVertices {
    fn default() -> Self {
        Self {
            slide: 0.0,
            direction: Vec3::Y,
            stays_on_edge: true,
        }
    }
}

impl SlideVertices {
    /// The edge that a vertex follows, and where it leads.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `vertex` - The vertex.
    fn edge(&self, mesh: &EditMesh, topology: &Topology, vertex: u32) -> Option<(u32, Vec3)> {
        let ways = topology.vertex_edges(vertex).iter().map(|edge| {
            let [a, b] = mesh.edges()[*edge as usize];
            let other = if a == vertex { b } else { a };
            (*edge, mesh.position(other) - mesh.position(vertex))
        });
        let close = |way: Vec3| way.normalize_or_zero().dot(self.direction);
        ways.max_by(|a, b| close(a.1).total_cmp(&close(b.1)))
    }
}

impl Operation for SlideVertices {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        let direction = gesture.moved.normalize_or(self.direction);
        let next = Self {
            direction,
            ..self.clone()
        };
        let topology = Topology::new(mesh);
        let selection = Selection::of(mesh);
        let away = |vertex: &u32| gesture.from_start(mesh.position(*vertex));
        let held = selection.elements(Domain::Vertex);
        let held = held.min_by(|a, b| away(a).total_cmp(&away(b)));
        let way = held.and_then(|vertex| next.edge(mesh, &topology, vertex));
        let slide = way.map_or(0.0, |(_, way)| gesture.share_of(way));
        let slide = match self.stays_on_edge {
            true => slide.clamp(0.0, 1.0),
            false => slide,
        };
        Self {
            slide: gesture.typed.unwrap_or(slide),
            ..next
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let slide = match self.stays_on_edge {
            true => finite(self.slide)?.clamp(0.0, 1.0),
            false => finite(self.slide)?,
        };
        let glides = selection.elements(Domain::Vertex).filter_map(|vertex| {
            let (edge, way) = self.edge(mesh, &topology, vertex)?;
            let parts = vec![along_edge(mesh, &topology, edge, vertex)];
            Some(Glide {
                vertex,
                rail: Rail { way, parts },
                part: slide,
            })
        });
        let glides: Vec<_> = glides.collect();
        match glides.is_empty() {
            true => Err(OperationError::new("there is no edge to slide on")),
            false => Ok(with_selection(glided(mesh, &topology, &glides), &selection)),
        }
    }
}

/// Refuses what is not a number.
///
/// # Arguments
///
/// * `number` - The number.
///
/// # Errors
///
/// Fails if it is infinite or not a number.
pub(crate) fn finite(number: f32) -> Result<f32, OperationError> {
    let is_finite = number.is_finite();
    is_finite
        .then_some(number)
        .ok_or_else(|| OperationError::new("a setting is not a number"))
}

/// Where the selected edges can go.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Errors
///
/// Fails if no edge is selected, if more than two of them meet, or if there is no surface to slide on.
fn rails_of(mesh: &EditMesh) -> Result<Vec<Rails>, OperationError> {
    let selection = selected(mesh)?;
    let topology = Topology::new(mesh);
    let is_selected = |edge: u32| selection.edges[edge as usize];
    let meets = |vertex: u32| {
        let edges = topology.vertex_edges(vertex).iter();
        edges.filter(|edge| is_selected(**edge)).count()
    };
    if !selection.edges.contains(&true) {
        return Err(OperationError::new("no edge is selected"));
    }
    if selection.elements(Domain::Vertex).any(|it| meets(it) > 2) {
        return Err(OperationError::new("more than two selected edges meet"));
    }
    let lines = chains(mesh, &topology, is_selected);
    let rails = all_rails(mesh, &topology, &lines);
    match rails.iter().any(Rails::can_move) {
        true => Ok(rails),
        false => Err(OperationError::new("there is no edge to slide on")),
    }
}

/// Slides that leave every vertex as far from the edges on one side.
///
/// # Arguments
///
/// * `rails` - Where the vertices can go.
/// * `slide` - How far to go, from -1 to 1.
/// * `side` - The side whose shape is taken.
fn even(rails: &[Rails], slide: f32, side: usize) -> Vec<Glide> {
    let moving = rails.iter().filter(|it| it.can_move());
    let distances = moving.map(|it| {
        let end = it.way(side).length();
        let signed = match slide < 0.0 {
            true => slide * it.way(1).length(),
            false => slide * it.way(0).length(),
        };
        end - signed * [1.0, -1.0][side]
    });
    let (sum, count) = distances.fold((0.0, 0.0), |(sum, count), it| (sum + it, count + 1.0));
    let distance = sum / f32::max(count, 1.0);
    let glides = rails.iter().map(|it| {
        let towards = it.way(side).length() - distance;
        let to = if towards >= 0.0 { side } else { 1 - side };
        let length = it.way(to).length();
        let share = match length > 0.0 {
            true => (towards.abs() / length).min(1.0),
            false => 0.0,
        };
        it.at(share * [1.0, -1.0][to])
    });
    glides.collect()
}
