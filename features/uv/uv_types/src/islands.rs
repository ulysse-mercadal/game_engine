use crate::groups::Groups;
use edit_mesh_types::{Domain, EditMesh, Topology, names, newell_normal};
use glam::Vec2;

/// Coordinates closer than this are the same point of the image.
const SAME_PLACE: f32 = 1e-5;

/// Two sides of faces that lie on the same edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fold {
    /// The corners at one end of the edge, then those at the other.
    pub ends: [[u32; 2]; 2],
    pub faces: [u32; 2],
}

/// How two faces meet at an edge. `None` for the border of a surface, and where more than two
/// faces meet. The faces turn in opposite directions, unless one of them is inside out.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `topology` - How the faces and the edges of the mesh touch.
/// * `edge` - Its number in the mesh.
pub(crate) fn fold(mesh: &EditMesh, topology: &Topology, edge: u32) -> Option<Fold> {
    let [one, other] = topology.edge_corners(edge).try_into().ok()?;
    let ends = [other, topology.next(other)];
    let is_same = mesh.corner_vertex(one) == mesh.corner_vertex(other);
    let [facing_one, facing_next] = if is_same { ends } else { [ends[1], ends[0]] };
    Some(Fold {
        ends: [[one, facing_one], [topology.next(one), facing_next]],
        faces: [one, other].map(|corner| topology.corner_face(corner)),
    })
}

/// Groups the faces that go together until a seam or the border of these faces.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `topology` - How the faces and the edges of the mesh touch.
/// * `faces` - The faces to work on. The others are left alone.
pub fn islands_of_seams(mesh: &EditMesh, topology: &Topology, faces: &[u32]) -> Vec<Vec<u32>> {
    let seams = mesh.values::<bool>(Domain::Edge, names::SEAM);
    join(mesh, topology, faces, |edge, _| {
        !seams.is_some_and(|seams| seams[edge as usize])
    })
}

/// Groups the faces that are together in the image.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `topology` - How the faces and the edges of the mesh touch.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `faces` - The faces to work on. The others are left alone.
pub fn islands_in_map(
    mesh: &EditMesh,
    topology: &Topology,
    uvs: &[Vec2],
    faces: &[u32],
) -> Vec<Vec<u32>> {
    join(mesh, topology, faces, |_, fold| is_same_fold(uvs, fold))
}

/// Whether two faces are together in the image.
///
/// # Arguments
///
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `fold` - Where the faces meet.
pub(crate) fn is_same_fold(uvs: &[Vec2], fold: &Fold) -> bool {
    let is_same = |[a, b]: [u32; 2]| is_same_place(uvs[a as usize], uvs[b as usize]);
    fold.ends.into_iter().all(is_same)
}

/// Whether two places are the same, without the errors of rounding.
///
/// # Arguments
///
/// * `one` - In texture coordinates.
/// * `other` - In texture coordinates.
pub(crate) fn is_same_place(one: Vec2, other: Vec2) -> bool {
    one.abs_diff_eq(other, SAME_PLACE)
}

/// Groups the faces that go together.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `topology` - How the faces and the edges of the mesh touch.
/// * `faces` - The faces to work on. The others are left alone.
/// * `is_joined` - Whether faces go together at an edge, from its number and how they meet there.
pub(crate) fn join(
    mesh: &EditMesh,
    topology: &Topology,
    faces: &[u32],
    is_joined: impl Fn(u32, &Fold) -> bool,
) -> Vec<Vec<u32>> {
    let mut is_chosen = vec![false; mesh.count(Domain::Face)];
    for face in faces {
        is_chosen[*face as usize] = true;
    }
    let mut groups = Groups::new(is_chosen.len());
    for edge in 0..mesh.count(Domain::Edge) as u32 {
        let Some(fold) = fold(mesh, topology, edge) else {
            continue;
        };
        let is_between = fold.faces.iter().all(|face| is_chosen[*face as usize]);
        if is_between && is_joined(edge, &fold) {
            groups.join(fold.faces[0], fold.faces[1]);
        }
    }
    groups.lists(faces)
}

/// Marks the edges where these faces are apart in the image, and unmarks those where they are
/// together.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `topology` - How the faces and the edges of the mesh touch.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `faces` - The faces to work on. The others are left alone.
/// * `seams` - Whether each edge of the mesh is a seam. It is changed.
pub fn mark_seams(
    mesh: &EditMesh,
    topology: &Topology,
    uvs: &[Vec2],
    faces: &[u32],
    seams: &mut [bool],
) {
    for edge in faces
        .iter()
        .flat_map(|face| mesh.face(*face).edges().collect::<Vec<_>>())
    {
        if let Some(fold) = fold(mesh, topology, edge) {
            seams[edge as usize] = !is_same_fold(uvs, &fold);
        }
    }
}

/// Resizes the islands of these faces around their middle, for the image to be as large on all
/// of them. The place that they take together stays the same.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `topology` - How the faces and the edges of the mesh touch.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `faces` - The faces to work on. The others are left alone.
pub fn even_sizes(mesh: &EditMesh, topology: &Topology, uvs: &mut [Vec2], faces: &[u32]) {
    let islands = islands_in_map(mesh, topology, uvs, faces);
    let areas = islands.iter().map(|faces| {
        let flat: f32 = faces.iter().map(|face| flat_area(mesh, uvs, *face)).sum();
        let real = faces.iter().map(|face| {
            let corners = mesh.face(*face).indices();
            let places = corners.map(|corner| mesh.position(mesh.corner_vertex(corner)));
            newell_normal(places).length() / 2.0
        });
        [flat, real.sum()]
    });
    let areas: Vec<[f32; 2]> = areas.collect();
    let sum = |index: usize| areas.iter().map(|area| area[index]).sum::<f32>();
    let usual = sum(0) / sum(1);
    for (faces, [flat, real]) in islands.iter().zip(&areas) {
        let scale = (real * usual / flat).sqrt();
        if !scale.is_finite() || scale <= 0.0 {
            continue;
        }
        let corners = faces.iter().flat_map(|face| mesh.face(*face).indices());
        let count = corners.clone().count() as f32;
        let center = corners
            .clone()
            .map(|corner| uvs[corner as usize])
            .sum::<Vec2>()
            / count;
        for corner in corners {
            let uv = &mut uvs[corner as usize];
            *uv = center + (*uv - center) * scale;
        }
    }
}

/// The area of a face in the image.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `face` - Its number in the mesh.
fn flat_area(mesh: &EditMesh, uvs: &[Vec2], face: u32) -> f32 {
    let places = mesh
        .face(face)
        .indices()
        .map(|corner| uvs[corner as usize].extend(0.0));
    newell_normal(places).length() / 2.0
}
