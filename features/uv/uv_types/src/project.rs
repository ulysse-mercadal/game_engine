use crate::islands::join;
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, Topology};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// The axis that a texture is wrapped around.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    X,
    #[default]
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    fn direction(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Y => Vec3::Y,
            Self::Z => Vec3::Z,
        }
    }

    /// Two others, to the right and up for those who look at the front of it.
    fn frame(self) -> [Vec3; 2] {
        match self {
            Self::X => [Vec3::NEG_Z, Vec3::Y],
            Self::Y => [Vec3::X, Vec3::NEG_Z],
            Self::Z => [Vec3::X, Vec3::Y],
        }
    }

    /// Two directions that go right and up on a surface with this normal, of length 1: walls
    /// stay upright, and floors have the north up.
    ///
    /// # Arguments
    ///
    /// * `normal` - The direction that the surface faces.
    pub fn upright(normal: Vec3) -> [Vec3; 2] {
        let [_, up] = Self::of(normal).frame();
        let up = up.reject_from_normalized(normal).normalize_or_zero();
        [up.cross(normal), up]
    }

    /// The closest one to a direction.
    ///
    /// # Arguments
    ///
    /// * `direction` - Of any length.
    fn of(direction: Vec3) -> Self {
        let size = direction.abs();
        match size.max_element() {
            most if most == size.y => Self::Y,
            most if most == size.x => Self::X,
            _ => Self::Z,
        }
    }
}

/// Lays faces flat as they are seen by someone. `right` and `up` are their directions, whose
/// lengths tell how large the result is.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `faces` - The faces to work on. The others are left alone.
/// * `right` - What goes to the right of the image.
/// * `up` - What goes to its top.
pub fn project_flat(mesh: &EditMesh, uvs: &mut [Vec2], faces: &[u32], [right, up]: [Vec3; 2]) {
    for face in faces {
        let corners = mesh.face(*face);
        for (corner, vertex) in corners.indices().zip(corners.vertices()) {
            let place = mesh.position(vertex);
            uvs[corner as usize] = Vec2::new(place.dot(right), -place.dot(up));
        }
    }
}

/// Projects an image from the six sides of a box. It is not mirrored on the sides that look back.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `faces` - The faces to work on. The others are left alone.
/// * `size` - The length that a whole image covers.
pub fn project_box(mesh: &EditMesh, uvs: &mut [Vec2], faces: &[u32], size: f32) {
    for face in faces {
        let normal = mesh.face_normal(*face);
        let axis = Axis::of(normal);
        let [right, up] = axis.frame();
        let side = normal.dot(axis.direction()).signum();
        let scale = 1.0 / size.max(f32::MIN_POSITIVE);
        project_flat(mesh, uvs, &[*face], [right * side * scale, up * scale]);
    }
}

/// Wraps an image around an axis that goes through the middle of the faces: like a label on a
/// can, or like a map on a globe if `is_round`.
/// A face goes on after a whole turn, instead of coming back through the image. At a pole, a
/// corner takes the direction of its face.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `faces` - The faces to work on. The others are left alone.
/// * `axis` - The one to go around.
/// * `is_round` - Whether it is a sphere, instead of a cylinder.
pub fn project_around(
    mesh: &EditMesh,
    uvs: &mut [Vec2],
    faces: &[u32],
    axis: Axis,
    is_round: bool,
) {
    let corners = faces.iter().flat_map(|face| mesh.face(*face).indices());
    let places = corners.map(|corner| mesh.position(mesh.corner_vertex(corner)));
    let places: Vec<_> = places.collect();
    let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
    let [low, high] = places.iter().fold(start, |[low, high], place| {
        [low.min(*place), high.max(*place)]
    });
    let center = (low + high) / 2.0;
    let along = axis.direction();
    let [right, up] = axis.frame();
    let height = (high - low).dot(along).max(f32::MIN_POSITIVE);
    let radius = |place: &Vec3| (*place - center).reject_from_normalized(along).length();
    let widest = places.iter().map(radius).fold(0.0, f32::max);
    for face in faces {
        let corners = mesh.face(*face);
        let middle = mesh.face_center(*face) - center;
        let middle_turn = middle.dot(-up).atan2(middle.dot(right));
        for (corner, vertex) in corners.indices().zip(corners.vertices()) {
            let place = mesh.position(vertex) - center;
            let aside = Vec2::new(place.dot(right), place.dot(-up));
            let turn = match aside.length() > widest * 1e-4 {
                true => aside.y.atan2(aside.x),
                false => middle_turn,
            };
            let away = (turn - middle_turn + PI).rem_euclid(TAU) - PI;
            let across = 0.5 - (middle_turn + away) / TAU;
            let down = match is_round {
                true => place.dot(along).atan2(aside.length()) / PI,
                false => place.dot(along) / height,
            };
            uvs[corner as usize] = Vec2::new(across, 0.5 - down);
        }
    }
}

/// Cuts a surface in parts that are almost flat, where it turns by more than `angle`, and lays
/// each of them flat. They are not arranged yet. Returns their faces.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `topology` - How the faces and the edges of the mesh touch.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `faces` - The faces to work on. The others are left alone.
/// * `angle` - In radians.
pub fn project_smart(
    mesh: &EditMesh,
    topology: &Topology,
    uvs: &mut [Vec2],
    faces: &[u32],
    angle: f32,
) -> Vec<Vec<u32>> {
    let sides = directions(mesh, faces, angle.clamp(0.02, PI / 2.0 - 0.01).cos());
    let mut side_of = vec![usize::MAX; mesh.faces().len()];
    for (face, side) in faces.iter().zip(closest(mesh, faces, &sides)) {
        side_of[*face as usize] = side;
    }
    let islands = join(mesh, topology, faces, |_, fold| {
        let [one, other] = fold.faces.map(|face| side_of[face as usize]);
        one == other
    });
    for faces in &islands {
        let normal = sides[side_of[faces[0] as usize]];
        project_flat(mesh, uvs, faces, Axis::upright(normal));
    }
    islands
}

/// Directions for each face to be close to one of them.
/// Each one starts from a face that has none yet, then goes to the middle of what is close.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `faces` - The faces to work on. The others are left alone.
/// * `limit` - The cosine of the largest angle to a face.
fn directions(mesh: &EditMesh, faces: &[u32], limit: f32) -> Vec<Vec3> {
    let mut left: Vec<Vec3> = faces.iter().map(|face| mesh.face_normal(*face)).collect();
    left.retain(|normal| *normal != Vec3::ZERO);
    let mut found = Vec::new();
    while let Some(first) = left.first() {
        let mut direction = *first;
        for _ in 0..4 {
            let near = left.iter().filter(|normal| normal.dot(direction) >= limit);
            direction = near.sum::<Vec3>().normalize_or(*first);
        }
        let count = left.len();
        left.retain(|normal| normal.dot(direction) < limit);
        if left.len() == count {
            direction = left.remove(0);
        }
        found.push(direction);
    }
    if found.is_empty() {
        found.push(Vec3::Z);
    }
    found
}

/// The closest direction for each face.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `faces` - The faces to work on. The others are left alone.
/// * `sides` - The directions.
fn closest(mesh: &EditMesh, faces: &[u32], sides: &[Vec3]) -> impl Iterator<Item = usize> {
    faces.iter().map(|face| {
        let normal = mesh.face_normal(*face);
        let ordered = (0..sides.len()).rev();
        let best = ordered.max_by(|a, b| {
            let [a, b] = [a, b].map(|side| sides[*side].dot(normal));
            a.total_cmp(&b)
        });
        best.unwrap_or(0)
    })
}

/// Moves and resizes faces for them to fill the image, without changing their shape.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `faces` - The faces to work on. The others are left alone.
pub fn fit(mesh: &EditMesh, uvs: &mut [Vec2], faces: &[u32]) {
    let corners = faces.iter().flat_map(|face| mesh.face(*face).indices());
    let start = [Vec2::INFINITY, Vec2::NEG_INFINITY];
    let [low, high] = corners.clone().fold(start, |[low, high], corner| {
        let uv = uvs[corner as usize];
        [low.min(uv), high.max(uv)]
    });
    let side = (high - low).max_element();
    let scale = if side > 0.0 { 1.0 / side } else { 1.0 };
    for corner in corners {
        let uv = &mut uvs[corner as usize];
        *uv = (*uv - (low + high) / 2.0) * scale + 0.5;
    }
}
