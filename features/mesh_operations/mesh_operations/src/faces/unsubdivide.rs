use crate::common::{agreeing_with_faces, selected_faces};
use crate::patchwork::{Around, Patchwork};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Mix, Topology};
use engine_api::ecs::Component;
use mesh_tools_types::{EdgeMarks, Selection};
use modeling_types::{Operation, OperationError};
use std::collections::{BTreeMap, HashSet};

/// Takes back a subdivision of the selected faces: makes one face of each square of four. They must
/// all have four sides.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.unsubdivide")]
pub struct Unsubdivide {
    /// How many subdivisions to take back. It stops before if the faces do not allow more.
    pub levels: u32,
}

impl Default for Unsubdivide {
    fn default() -> Self {
        Self { levels: 1 }
    }
}

impl Operation for Unsubdivide {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if self.levels == 0 {
            return Ok(mesh.clone());
        }
        let mut result = once(mesh)?;
        for _ in 1..self.levels {
            match once(&result) {
                Ok(next) => result = next,
                Err(_) => break,
            }
        }
        Ok(result)
    }
}

/// What a vertex was before the subdivision.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Was {
    /// A vertex already.
    Vertex,
    /// The middle of an edge.
    Edge,
    /// The middle of a face.
    Face,
}

impl Was {
    /// The opposite corner in a face with four sides.
    fn opposite(self) -> Self {
        match self {
            Self::Vertex => Self::Face,
            Self::Face => Self::Vertex,
            Self::Edge => Self::Edge,
        }
    }
}

/// Takes back one subdivision.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Errors
///
/// Fails if no face is selected, or if they cannot come from a subdivision.
fn once(mesh: &EditMesh) -> Result<EditMesh, OperationError> {
    let selection = selected_faces(mesh)?;
    let topology = Topology::new(mesh);
    let result = before(mesh, &topology, &selection).and_then(|was| {
        let is_inside = |vertex: u32| {
            let mut faces = topology.vertex_faces(vertex);
            faces.all(|face| selection.faces[face as usize])
        };
        let all = (0..).zip(&was);
        let removed = all.map(|(vertex, was)| match was {
            Some(Was::Face) => true,
            Some(Was::Edge) => is_inside(vertex),
            _ => false,
        });
        joined(mesh, &topology, &was, &removed.collect::<Vec<_>>())
    });
    result.ok_or_else(|| OperationError::new("these faces do not come from a subdivision"))
}

/// Makes one face and one edge of the ones around the vertices that a subdivision added. `None` if
/// a face would have less than three corners.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `was` - What each vertex was.
/// * `removed` - Whether each vertex leaves.
fn joined(
    mesh: &EditMesh,
    topology: &Topology,
    was: &[Option<Was>],
    removed: &[bool],
) -> Option<EditMesh> {
    let marks = EdgeMarks::new(mesh);
    let mut patchwork = Patchwork::new(mesh);
    let vertices = || {
        (0..)
            .zip(was)
            .filter(|(vertex, _)| removed[*vertex as usize])
    };
    vertices().for_each(|(vertex, _)| patchwork.remove_vertex(vertex));
    for (vertex, _) in vertices().filter(|(_, was)| **was == Some(Was::Edge)) {
        if let [(one, a), (other, b)] = halves(mesh, topology, was, vertex)[..] {
            let from = if marks.is_marked(one) { one } else { other };
            patchwork.edge([a, b], Mix::copy(from));
        }
    }
    for (vertex, _) in vertices().filter(|(_, was)| **was == Some(Was::Face)) {
        let mut around = around(mesh, topology, vertex)?;
        around.retain(|(vertex, _)| !removed[*vertex as usize]);
        if around.len() < 3 {
            return None;
        }
        patchwork.add(around, Mix::average(topology.vertex_faces(vertex)));
        for face in topology.vertex_faces(vertex) {
            patchwork.replace(face, Vec::new());
        }
    }
    Some(agreeing_with_faces(patchwork.finish()))
}

/// The edges from the middle of one to its ends, each with this end.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `was` - What each vertex was.
/// * `middle` - The vertex in the middle of the edge.
fn halves(
    mesh: &EditMesh,
    topology: &Topology,
    was: &[Option<Was>],
    middle: u32,
) -> Vec<(u32, u32)> {
    let edges = topology.vertex_edges(middle).iter().copied();
    let halves = edges.filter_map(|edge| {
        let mut ends = mesh.edges()[edge as usize].into_iter();
        let end = ends.find(|end| was[*end as usize] == Some(Was::Vertex))?;
        Some((edge, end))
    });
    halves.collect()
}

/// Finds what each vertex of the selected faces was before a subdivision, or `None` if there was
/// none. The others have no value.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `selection` - What is selected.
fn before(mesh: &EditMesh, topology: &Topology, selection: &Selection) -> Option<Vec<Option<Was>>> {
    let faces: Vec<_> = selection.elements(Domain::Face).collect();
    if faces.iter().any(|face| mesh.face(*face).len() != 4) {
        return None;
    }
    let mut found = vec![None; mesh.count(Domain::Vertex)];
    for face in faces {
        if mesh
            .face(face)
            .vertices()
            .all(|vertex| found[vertex as usize].is_some())
        {
            continue;
        }
        let ways = [
            [Was::Vertex, Was::Edge],
            [Was::Edge, Was::Vertex],
            [Was::Face, Was::Edge],
            [Was::Edge, Was::Face],
        ];
        let ways = ways.into_iter();
        let ways = ways.filter_map(|first| spread(mesh, topology, selection, face, first));
        let best = ways.min_by_key(|way| oddity(topology, selection, way))?;
        if oddity(topology, selection, &best)[0] > 0 {
            return None;
        }
        for (vertex, was) in best {
            found[vertex as usize] = Some(was);
        }
    }
    Some(found)
}

/// How unlikely a way to see some vertices is: how many middles of faces are on a border or next to
/// a face that is not selected, then how many have not four faces around them, and how many there are.
///
/// # Arguments
///
/// * `topology` - The topology of the mesh.
/// * `selection` - What is selected.
/// * `was` - What each vertex was.
fn oddity(topology: &Topology, selection: &Selection, was: &BTreeMap<u32, Was>) -> [usize; 3] {
    let middles = || was.iter().filter(|(_, was)| **was == Was::Face);
    let is_border = |vertex: u32| {
        let mut edges = topology.vertex_edges(vertex).iter();
        let mut faces = topology.vertex_faces(vertex);
        edges.any(|edge| topology.edge_corners(*edge).len() != 2)
            || faces.any(|face| !selection.faces[face as usize])
    };
    [
        middles().filter(|(vertex, _)| is_border(**vertex)).count(),
        middles()
            .filter(|(vertex, _)| topology.vertex_edges(**vertex).len() != 4)
            .count(),
        middles().count(),
    ]
}

/// Finds what each vertex linked to a face by others was. `None` if a vertex would be two things.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `selection` - What is selected. The selected faces have four sides.
/// * `start` - The face to start from.
/// * `first` - What the first two corners of this face were.
fn spread(
    mesh: &EditMesh,
    topology: &Topology,
    selection: &Selection,
    start: u32,
    first: [Was; 2],
) -> Option<BTreeMap<u32, Was>> {
    let mut found: BTreeMap<_, _> = mesh.face(start).vertices().zip(first).collect();
    let mut waiting = vec![start];
    let mut is_known = HashSet::from([start]);
    while let Some(face) = waiting.pop() {
        let vertices: Vec<_> = mesh.face(face).vertices().collect();
        for side in 0..4 {
            let Some(was) = found.get(&vertices[side]).copied() else {
                continue;
            };
            let opposite = found.entry(vertices[(side + 2) % 4]);
            if *opposite.or_insert(was.opposite()) != was.opposite() {
                return None;
            }
        }
        let is_edge = |side: usize| found[&vertices[side]] == Was::Edge;
        if is_edge(0) == is_edge(1) {
            return None;
        }
        let edges = mesh.face(face).edges().collect::<Vec<_>>();
        let others = edges.iter().flat_map(|edge| topology.edge_faces(*edge));
        let others = others.filter(|other| selection.faces[*other as usize]);
        waiting.extend(others.filter(|other| is_known.insert(*other)));
    }
    Some(found)
}

/// The vertices around one, in the order of its faces, each with a corner. `None` if the faces do
/// not go all around.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `vertex` - The vertex in the middle. Its faces have four sides.
fn around(mesh: &EditMesh, topology: &Topology, vertex: u32) -> Option<Around> {
    let corners = topology.vertex_corners(vertex);
    let first = *corners.first()?;
    let mut around = Vec::new();
    let mut corner = first;
    for _ in 0..corners.len() {
        let next = topology.next(corner);
        for side in [next, topology.next(next)] {
            around.push((mesh.corner_vertex(side), Mix::copy(side)));
        }
        let last = topology.previous(corner);
        let [one, other] = *topology.edge_corners(mesh.corner_edge(last)) else {
            return None;
        };
        corner = if one == last { other } else { one };
        if mesh.corner_vertex(corner) != vertex {
            return None;
        }
    }
    (corner == first).then_some(around)
}
