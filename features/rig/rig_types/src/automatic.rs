use crate::heat::Surface;
use edit_mesh_types::{Domain, EditMesh, EditMeshError, Weight, Weights};
use glam::Vec3;
use std::num::NonZero;
use std::thread;

/// A bone, for the vertices around it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoneShape {
    /// Its name in the skeleton. The group with its weights gets the same.
    pub name: String,
    pub start: Vec3,
    /// It goes in a straight line to each one of these.
    pub ends: Vec<Vec3>,
}

/// A bone and the closest point of it.
#[derive(Clone, Copy)]
struct Near {
    bone: usize,
    distance: f32,
    is_inside: bool,
}

/// Weights below this do not show.
const LEAST: f64 = 0.01;
/// Bones this close to each other, compared to their distance, are as close.
const AS_CLOSE: f32 = 1.0001;
/// The cosine between the way to a bone and the outside of the surface, past which the bone is
/// on the other side of it.
const OUTSIDE: f32 = 0.25;
/// The shortest distance to a bone, compared to the size of the mesh.
const SHORTEST: f32 = 1e-3;

/// Finds how much each bone pulls each vertex. Each bone warms the vertices it is the closest to,
/// and the heat spreads on the surface: a vertex between two bones follows both.
///
/// Groups that are not about these bones stay.
///
/// # Arguments
///
/// * `mesh` - the mesh to attach
/// * `positions` - where its vertices are, in the same space as the bones
/// * `bones` - all of them
///
/// # Errors
///
/// If the mesh refuses the weights.
pub fn automatic_weights(
    mesh: &EditMesh,
    positions: &[Vec3],
    bones: &[BoneShape],
) -> Result<Weights, EditMeshError> {
    let surface = Surface::new(mesh, positions);
    let normals = normals(mesh, positions);
    let closest = positions.iter().zip(normals);
    let mut closest: Vec<_> = closest
        .map(|(it, normal)| nearest(*it, normal, bones))
        .collect();
    warm_every_part(&surface, &mut closest);
    let least = size(positions) * SHORTEST;
    let pulls = closest.iter().map(|near| match near.first() {
        Some(first) if first.is_inside => f64::from(first.distance.max(least)).powi(-2),
        _ => 0.0,
    });
    let pulls: Vec<_> = pulls.collect();
    let heat = spread_all(bones.len(), |bone| {
        let sources = closest.iter().map(|near| {
            let is_near = near.iter().any(|it| it.bone == bone);
            if is_near {
                1.0 / near.len() as f64
            } else {
                0.0
            }
        });
        surface.spread(&pulls, &sources.collect::<Vec<_>>())
    });
    merge(mesh, bones, &heat)
}

/// Does the work of each bone, several at once.
///
/// # Arguments
///
/// * `count` - how many bones there are
/// * `spread` - gives the heat of every vertex for a bone
fn spread_all(count: usize, spread: impl Fn(usize) -> Vec<f64> + Sync) -> Vec<Vec<f64>> {
    let mut heat = vec![Vec::new(); count];
    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    let size = count.div_ceil(threads).max(1);
    thread::scope(|scope| {
        for (part, results) in heat.chunks_mut(size).enumerate() {
            let spread = &spread;
            scope.spawn(move || {
                for (index, result) in results.iter_mut().enumerate() {
                    *result = spread(part * size + index);
                }
            });
        }
    });
    heat
}

/// Puts the weights of the bones with the groups that the mesh already has.
///
/// # Arguments
///
/// * `mesh` - what has the other groups
/// * `bones` - those with new weights
/// * `heat` - for each bone, the one of every vertex
fn merge(
    mesh: &EditMesh,
    bones: &[BoneShape],
    heat: &[Vec<f64>],
) -> Result<Weights, EditMeshError> {
    let old = mesh.weights();
    let is_kept = |name: &String| bones.iter().all(|bone| bone.name != *name);
    let kept: Vec<_> = old
        .groups()
        .iter()
        .filter(|name| is_kept(name))
        .cloned()
        .collect();
    let places: Vec<_> = old
        .groups()
        .iter()
        .map(|name| kept.iter().position(|it| it == name))
        .collect();
    let vertices = (0..mesh.count(Domain::Vertex)).map(|vertex| {
        let others = old.of(vertex as u32).iter().filter_map(|weight| {
            let group = places[weight.group as usize]? as u32;
            Some(Weight { group, ..*weight })
        });
        let pulled = heat.iter().enumerate().filter_map(|(bone, heat)| {
            let group = (kept.len() + bone) as u32;
            let value = heat[vertex].min(1.0);
            (value >= LEAST).then_some(Weight {
                group,
                value: value as f32,
            })
        });
        others.chain(pulled).collect()
    });
    let vertices = vertices.collect();
    let names = bones.iter().map(|bone| bone.name.clone());
    Weights::new(kept.iter().cloned().chain(names).collect(), vertices)
}

/// The bones that are the closest to a vertex, among those that are inside of the mesh as seen
/// from there. Among all of them if there is none.
///
/// # Arguments
///
/// * `position` - where the vertex is
/// * `normal` - towards the outside of the mesh
/// * `bones` - all of them
fn nearest(position: Vec3, normal: Vec3, bones: &[BoneShape]) -> Vec<Near> {
    let near = bones.iter().enumerate().filter_map(|(bone, shape)| {
        let points = shape
            .ends
            .iter()
            .map(|end| closest(position, [shape.start, *end]));
        let ways = points.map(|point| point - position);
        let way = ways.min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?;
        Some(Near {
            bone,
            distance: way.length(),
            is_inside: way.normalize_or_zero().dot(normal) < OUTSIDE,
        })
    });
    let mut near: Vec<_> = near.collect();
    if near.iter().any(|it| it.is_inside) {
        near.retain(|it| it.is_inside);
    }
    let shortest = near
        .iter()
        .map(|it| it.distance)
        .fold(f32::INFINITY, f32::min);
    near.retain(|it| it.distance <= shortest * AS_CLOSE);
    near
}

/// Takes the closest bones as good enough in the separate parts of a mesh that no bone is inside
/// of, such as a hat.
///
/// # Arguments
///
/// * `surface` - tells which vertices are together
/// * `closest` - the bones of each vertex
fn warm_every_part(surface: &Surface, closest: &mut [Vec<Near>]) {
    let mut is_seen = vec![false; closest.len()];
    for start in 0..closest.len() {
        if is_seen[start] {
            continue;
        }
        is_seen[start] = true;
        let mut part = vec![start];
        let mut next = 0;
        while let Some(vertex) = part.get(next) {
            for (other, _) in surface.around(*vertex) {
                let other = *other as usize;
                if !std::mem::replace(&mut is_seen[other], true) {
                    part.push(other);
                }
            }
            next += 1;
        }
        let is_warm = |vertex: &usize| closest[*vertex].iter().any(|it| it.is_inside);
        if !part.iter().any(is_warm) {
            for vertex in part {
                closest[vertex]
                    .iter_mut()
                    .for_each(|it| it.is_inside = true);
            }
        }
    }
}

/// The point of a line that is the closest to another one.
///
/// # Arguments
///
/// * `point` - the other one
/// * `line` - its two ends
fn closest(point: Vec3, [start, end]: [Vec3; 2]) -> Vec3 {
    let along = end - start;
    let ratio = (point - start).dot(along) / along.length_squared();
    let ratio = if ratio.is_finite() {
        ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    start + along * ratio
}

/// The direction of the outside at each vertex.
///
/// # Arguments
///
/// * `mesh` - what gives the faces
/// * `positions` - where its vertices are
fn normals(mesh: &EditMesh, positions: &[Vec3]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for face in mesh.faces() {
        let points = face.vertices().map(|vertex| positions[vertex as usize]);
        let points: Vec<_> = points.collect();
        let normal = edit_mesh_types::newell_normal(points.iter().copied());
        for vertex in face.vertices() {
            normals[vertex as usize] += normal;
        }
    }
    normals.into_iter().map(Vec3::normalize_or_zero).collect()
}

/// The length of the diagonal of the box around points.
///
/// # Arguments
///
/// * `points` - in any order
fn size(points: &[Vec3]) -> f32 {
    let low = points.iter().copied().reduce(Vec3::min).unwrap_or_default();
    let high = points.iter().copied().reduce(Vec3::max).unwrap_or_default();
    low.distance(high).max(f32::MIN_POSITIVE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEIGHT: usize = 20;

    /// A closed tube with a radius of 0.2, from the ground to 2 meters.
    fn tube(offset: Vec3) -> (Vec<Vec3>, Vec<Vec<u32>>) {
        let sides = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z];
        let rows = (0..=HEIGHT).map(|row| Vec3::Y * (row as f32 * 0.1) + offset);
        let points = rows.flat_map(|row| sides.map(|side| row + side * 0.2));
        let index = |row: usize, side: usize| (row * 4 + side % 4) as u32;
        let walls = (0..HEIGHT).flat_map(|row| (0..4).map(move |side| (row, side)));
        let walls = walls.map(|(row, side)| {
            vec![
                index(row, side),
                index(row + 1, side),
                index(row + 1, side + 1),
                index(row, side + 1),
            ]
        });
        let ends = [
            vec![0, 1, 2, 3],
            [3, 2, 1, 0].map(|side| index(HEIGHT, side)).to_vec(),
        ];
        (points.collect(), walls.chain(ends).collect())
    }

    fn mesh((points, faces): &(Vec<Vec3>, Vec<Vec<u32>>)) -> EditMesh {
        EditMesh::new(points.clone(), faces, &[]).unwrap()
    }

    fn bone(name: &str, start: Vec3, end: Vec3) -> BoneShape {
        BoneShape {
            name: name.to_owned(),
            start,
            ends: vec![end],
        }
    }

    fn arm() -> [BoneShape; 2] {
        [
            bone("low", Vec3::ZERO, Vec3::Y),
            bone("high", Vec3::Y, Vec3::Y * 2.0),
        ]
    }

    #[test]
    fn the_joint_follows_both_bones() {
        let tube = mesh(&tube(Vec3::ZERO));
        let weights = automatic_weights(&tube, tube.positions(), &arm()).unwrap();
        let mut last = 1.0;
        for row in 0..=HEIGHT as u32 {
            let [low, high] = [0, 1].map(|group| weights.value(row * 4, group));
            assert!((low + high - 1.0).abs() < 0.02, "{row}: {low} {high}");
            assert!(low <= last + 1e-3, "{row}: {low} after {last}");
            last = low;
        }
        assert!(weights.value(0, 0) > 0.95 && weights.value(80, 1) > 0.95);
        assert!((weights.value(40, 0) - 0.5).abs() < 0.05);
        let near = weights.value(44, 0);
        assert!(near > 0.1 && near < 0.5, "{near}");
    }

    #[test]
    fn a_leg_does_not_follow_the_bone_of_the_other() {
        let legs = [0.0, 0.45].map(|x| tube(Vec3::X * x));
        let count = legs[0].0.len() as u32;
        let others = legs[1]
            .1
            .iter()
            .map(|face| face.iter().map(|it| it + count).collect());
        let faces: Vec<Vec<u32>> = legs[0].1.iter().cloned().chain(others).collect();
        let points = legs.iter().flat_map(|leg| leg.0.clone()).collect();
        let mesh = EditMesh::new(points, &faces, &[]).unwrap();
        let up = Vec3::Y * 2.0;
        let bones = [
            bone("left", Vec3::ZERO, up),
            bone("right", Vec3::X * 0.45, Vec3::X * 0.45 + up),
        ];
        let weights = automatic_weights(&mesh, mesh.positions(), &bones).unwrap();
        for vertex in 0..count {
            assert!(weights.value(vertex, 0) > 0.98 && weights.value(vertex, 1) < 0.02);
            assert!(weights.value(vertex + count, 1) > 0.98);
        }
    }

    #[test]
    fn what_no_bone_is_inside_of_follows_the_closest() {
        let mesh = mesh_testing::cube();
        let bones = [
            bone("close", Vec3::Y * 2.0, Vec3::Y * 3.0),
            bone("far", Vec3::Y * 9.0, Vec3::Y * 10.0),
        ];
        let weights = automatic_weights(&mesh, mesh.positions(), &bones).unwrap();
        assert!((0..8).all(|vertex| weights.value(vertex, 0) > 0.99));
    }

    #[test]
    fn other_groups_stay() {
        let mut tube = mesh(&tube(Vec3::ZERO));
        let groups = ["low", "wind"].map(str::to_owned).to_vec();
        let vertex = [0, 1].map(|group| Weight { group, value: 0.25 }).to_vec();
        let vertices = vec![vertex; tube.count(Domain::Vertex)];
        tube.set_weights(Weights::new(groups, vertices).unwrap())
            .unwrap();
        let weights = automatic_weights(&tube, tube.positions(), &arm()).unwrap();
        assert_eq!(weights.groups(), ["wind", "low", "high"]);
        assert_eq!(weights.value(0, 0), 0.25);
        assert!(weights.value(0, 1) > 0.95);
    }

    #[test]
    fn nothing_breaks_without_faces_or_bones() {
        let points = vec![Vec3::ZERO, Vec3::X];
        let mesh = EditMesh::new(points, &[], &[]).unwrap();
        let weights = automatic_weights(&mesh, mesh.positions(), &arm()).unwrap();
        assert_eq!(weights.value(1, 0), 1.0);
        assert!(automatic_weights(&mesh, mesh.positions(), &[]).is_ok());
    }
}
