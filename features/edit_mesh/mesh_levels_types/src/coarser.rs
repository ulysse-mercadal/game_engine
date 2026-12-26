use crate::{Levels, painted};
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Relief, Topology};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

/// What a vertex was before the faces were cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Vertex,
    Edge,
    Face,
}

/// What the corners of a cut face are, from the one that was a vertex.
const AROUND: [Origin; 4] = [Origin::Vertex, Origin::Edge, Origin::Face, Origin::Edge];

/// The same shape with larger faces and one more level of details. `None` if the faces do not come from larger ones that were
/// cut in four.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `levels` - The ones of this mesh, as many as it has.
pub fn rebuilt(mesh: &EditMesh, levels: &Levels) -> Option<EditMesh> {
    let topology = &Topology::new(mesh);
    let origins = origins(mesh, topology)?;
    let (coarse, corners) = merged(mesh, topology, &origins)?;
    let corners = corners.into_iter();
    let squares: Vec<_> = corners.map(|corner| around(topology, corner)).collect();
    let fine = levels.raised(mesh, levels.count());
    let deeper = Levels::new(&coarse, levels.count() + 1);
    let vertices = old_vertices(mesh, levels, &squares);
    let mut places = vec![Vec3::ZERO; fine.count(Domain::Vertex)];
    let points = deeper.squares(deeper.count()).points();
    for (point, old) in points.iter().zip(&vertices) {
        places[*point as usize] = fine.position(*old);
    }
    let rebuilt = deeper.reshaped(&coarse, deeper.count(), &places);
    let faces = old_faces(topology, levels, &squares);
    Some(painted::taken_from(&fine, rebuilt, &vertices, &faces))
}

/// The vertex of the last level for each point of the details, once the mesh has larger faces and one more level.
///
/// # Arguments
///
/// * `mesh` - The mesh with the small faces.
/// * `levels` - Its levels.
/// * `squares` - The corners of the small face that each corner of the large ones comes from.
fn old_vertices(mesh: &EditMesh, levels: &Levels, squares: &[[u32; 4]]) -> Vec<u32> {
    /// The corners of a face for the four points of a square.
    const CORNERS: [usize; 4] = [0, 1, 3, 2];
    let level = levels.count();
    let vertices = squares.iter().flat_map(|corners| {
        (0..Relief::points(level + 1)).map(move |index| {
            if level == 0 {
                return mesh.corner_vertex(corners[CORNERS[index]]);
            }
            let sides = [level, level + 1].map(Relief::side);
            levels.squares(level).points()[inside(index, sides, *corners)]
        })
    });
    vertices.collect()
}

/// The face of the last level for each cell of the details, once the mesh has larger faces and one more level.
///
/// # Arguments
///
/// * `topology` - What is around each element of the mesh with the small faces.
/// * `levels` - Its levels.
/// * `squares` - The corners of the small face that each corner of the large ones comes from.
fn old_faces(topology: &Topology, levels: &Levels, squares: &[[u32; 4]]) -> Vec<u32> {
    let level = levels.count();
    if level == 0 {
        let faces = squares
            .iter()
            .map(|[first, ..]| topology.corner_face(*first));
        return faces.collect();
    }
    let known: Vec<_> = levels.squares(level).faces().collect();
    let sides = [level, level + 1].map(|level| Relief::side(level) - 1);
    let faces = squares.iter().flat_map(|corners| {
        let cells = 0..Relief::cells(level + 1);
        cells.map(|index| known[inside(index, sides, *corners)])
    });
    faces.collect()
}

/// The four corners of a face, from one of them.
///
/// # Arguments
///
/// * `topology` - What is around each element of the mesh.
/// * `first` - The first corner.
fn around(topology: &Topology, first: u32) -> [u32; 4] {
    let second = topology.next(first);
    let third = topology.next(second);
    [first, second, third, topology.next(third)]
}

/// Where a point or a cell of a large square is in the squares of the four corners that it is made of.
///
/// # Arguments
///
/// * `index` - The place in the large square.
/// * `sides` - How many there are along a side of a small square, then of the large one.
/// * `corners` - The corners that have the small ones, in their order around the face.
fn inside(index: usize, sides: [usize; 2], corners: [u32; 4]) -> usize {
    let [side, large_side] = sides;
    let last = large_side - 1;
    let [column, row] = [index % large_side, index / large_side];
    let (nth, along, across) = match (column >= side, row >= side) {
        (false, false) => (0, column, row),
        (true, false) => (1, row, last - column),
        (true, true) => (2, last - column, last - row),
        (false, true) => (3, last - row, column),
    };
    corners[nth] as usize * side.pow(2) + across * side + along
}

/// What each vertex was. `None` if the faces were not cut in four.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each of its elements.
fn origins(mesh: &EditMesh, topology: &Topology) -> Option<Vec<Origin>> {
    let faces = mesh.count(Domain::Face) as u32;
    if faces == 0 || mesh.faces().any(|face| face.len() != 4) {
        return None;
    }
    let mut origins = vec![None; mesh.count(Domain::Vertex)];
    for face in 0..faces {
        let mut vertices = mesh.face(face).vertices();
        if vertices.all(|vertex| origins[vertex as usize].is_some()) {
            continue;
        }
        let ways = (0..4).filter_map(|turn| {
            let part = part_from(mesh, topology, face, turn)?;
            Some((unusual(topology, &part), part))
        });
        let best = ways.reduce(|best, way| if way.0 < best.0 { way } else { best });
        for (vertex, origin) in best?.1 {
            origins[vertex as usize].get_or_insert(origin);
        }
    }
    let known = origins.into_iter().map(|it| it.unwrap_or(Origin::Vertex));
    let known: Vec<_> = known.collect();
    let is_whole = |vertex: usize| is_whole(mesh, topology, &known, vertex as u32);
    (0..known.len()).all(is_whole).then_some(known)
}

/// How many faces would not have four sides.
///
/// # Arguments
///
/// * `topology` - What is around each element.
/// * `part` - What the vertices of a part of the mesh would have been.
fn unusual(topology: &Topology, part: &[(u32, Origin)]) -> usize {
    let centers = part.iter().filter(|(_, origin)| *origin == Origin::Face);
    let unusual = centers.filter(|(vertex, _)| topology.vertex_edges(*vertex).len() != 4);
    unusual.count()
}

/// What the vertices of a part of the mesh were, if a corner of one of its faces was a vertex. `None` if that cannot be.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each of its elements.
/// * `face` - The face.
/// * `turn` - Which one of its corners was a vertex.
fn part_from(
    mesh: &EditMesh,
    topology: &Topology,
    face: u32,
    turn: usize,
) -> Option<Vec<(u32, Origin)>> {
    let mut known = HashMap::new();
    let mut seen = HashSet::from([face]);
    let mut left = vec![(face, turn)];
    while let Some((face, turn)) = left.pop() {
        let corners = mesh.face(face);
        for (nth, corner) in (0..).zip(corners.indices()) {
            let origin = AROUND[(nth + 4 - turn) % 4];
            let vertex = mesh.corner_vertex(corner);
            if *known.entry(vertex).or_insert(origin) != origin {
                return None;
            }
        }
        let others = corners.edges().flat_map(|edge| topology.edge_corners(edge));
        for other in others.map(|corner| topology.corner_face(*corner)) {
            if seen.insert(other) {
                left.push((other, turn_of(mesh, other, &known)?));
            }
        }
    }
    Some(known.into_iter().collect())
}

/// Which corner of a face was a vertex, from two that are known.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `face` - The face.
/// * `known` - What some vertices were.
fn turn_of(mesh: &EditMesh, face: u32, known: &HashMap<u32, Origin>) -> Option<usize> {
    (0..4).find(|turn| {
        let vertices = mesh.face(face).vertices().enumerate();
        let mut origins = vertices.filter_map(|(nth, vertex)| Some((nth, *known.get(&vertex)?)));
        origins.all(|(nth, origin)| AROUND[(nth + 4 - turn) % 4] == origin)
    })
}

/// Whether all that a vertex was is still around it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each of its elements.
/// * `origins` - What each vertex was.
/// * `vertex` - The vertex.
fn is_whole(mesh: &EditMesh, topology: &Topology, origins: &[Origin], vertex: u32) -> bool {
    let edges = topology.vertex_edges(vertex);
    let is_inside = |edge: &u32| topology.edge_corners(*edge).len() == 2;
    let ends = edges.iter().flat_map(|edge| mesh.edges()[*edge as usize]);
    let is_end = |end: &u32| *end != vertex && origins[*end as usize] == Origin::Vertex;
    match origins[vertex as usize] {
        Origin::Vertex => ends.filter(is_end).count() == 0,
        Origin::Edge => ends.filter(is_end).count() == 2,
        Origin::Face => edges.len() >= 3 && edges.iter().all(is_inside),
    }
}

/// The mesh before its faces were cut, with the corner that each of its corners was. `None` if two of its edges or of its
/// corners would be the same.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each of its elements.
/// * `origins` - What each vertex was.
fn merged(
    mesh: &EditMesh,
    topology: &Topology,
    origins: &[Origin],
) -> Option<(EditMesh, Vec<u32>)> {
    let mut builder = MeshBuilder::new(mesh);
    let mut vertices = vec![None; origins.len()];
    for (vertex, new) in (0..).zip(&mut vertices) {
        if origins[vertex as usize] == Origin::Vertex {
            *new = Some(builder.copy_vertex(vertex));
        }
    }
    let of = |origin: Origin| {
        let all = (0..).zip(origins);
        all.filter(move |(_, it)| **it == origin)
            .map(|(vertex, _): (u32, _)| vertex)
    };
    for vertex in of(Origin::Edge) {
        let sides = topology.vertex_edges(vertex).iter().filter_map(|edge| {
            let [a, b] = mesh.edges()[*edge as usize];
            let end = if a == vertex { b } else { a };
            Some((*edge, vertices[end as usize]?))
        });
        let sides: Vec<_> = sides.collect();
        let [(edge, a), (_, b)] = sides[..] else {
            return None;
        };
        builder.edge([a, b], Mix::copy(edge))?;
    }
    let count = of(Origin::Edge).count();
    let mut corners = Vec::with_capacity(mesh.count(Domain::Face));
    for vertex in of(Origin::Face) {
        let start = corners.len();
        let face = corners_around(topology, vertex, &mut corners)?;
        let new = corners[start..].iter().map(|corner| {
            let old = mesh.corner_vertex(*corner);
            Some((vertices[old as usize]?, Mix::copy(*corner)))
        });
        let new: Option<Vec<_>> = new.collect();
        builder.face(new?, Mix::copy(face))?;
    }
    let mut coarse = builder.finish();
    coarse.set_relief(None).ok()?;
    let is_same =
        coarse.count(Domain::Edge) == count && coarse.count(Domain::Corner) == corners.len();
    is_same.then_some((coarse, corners))
}

/// Finds the corners of a large face, in its order. Returns the first of the small faces that it was cut in. `None` if they
/// do not go all around.
///
/// # Arguments
///
/// * `topology` - What is around each element of the mesh.
/// * `center` - The vertex in the middle of the large face.
/// * `corners` - Gets the corner of each small face that was one of the large face.
fn corners_around(topology: &Topology, center: u32, corners: &mut Vec<u32>) -> Option<u32> {
    let around = topology.vertex_corners(center);
    let first = *around.iter().min()?;
    let mut current = first;
    for _ in around {
        corners.push(topology.next(topology.next(current)));
        let before = topology.previous(current);
        let edge = topology.vertex_edges(center).iter();
        let mut pairs = edge.map(|edge| topology.edge_corners(*edge));
        let pair = pairs.find(|pair| pair.contains(&before))?;
        current = *pair.iter().find(|corner| **corner != before)?;
        if !around.contains(&current) {
            return None;
        }
    }
    (current == first).then(|| topology.corner_face(first))
}
