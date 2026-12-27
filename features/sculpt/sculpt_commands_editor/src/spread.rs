use edit_mesh_types::Domain;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::Icon;
use glam::Vec3;
use mesh_tools_types::in_parallel;
use sculpt_editor_types::SculptSpread;
use sculpt_types::{SculptInput, SpreadInput, SpreadMade};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// With more corners, a face is only crossed from one to another, and not between two of them.
const MOST_CORNERS: usize = 8;

const SHIFT_ALT: Modifiers = Modifiers::SHIFT.plus(Modifiers::ALT);

/// What grows from the place that the user points at.
pub const ALL: [SculptSpread; 4] = [
    SculptSpread {
        id: "sculpt.spread_mask",
        label: "Mask along the surface",
        help: "Protects all that is close",
        icon: Icon::Mask,
        order: 0,
        shortcut: Some(KeyboardShortcut::new(Modifiers::SHIFT, Key::A)),
        made: SpreadMade::Mask,
        ways: |input| along(input.sculpture, corners(input)),
        is_length: true,
    },
    SculptSpread {
        id: "sculpt.spread_mask_normals",
        label: "Mask up to the ridges",
        help: "Protects what looks the same way",
        icon: Icon::AlongNormals,
        order: 1,
        shortcut: Some(KeyboardShortcut::new(SHIFT_ALT, Key::A)),
        made: SpreadMade::Mask,
        ways: turns,
        is_length: false,
    },
    SculptSpread {
        id: "sculpt.spread_group",
        label: "Group along the surface",
        help: "Puts all that is close in a new group",
        icon: Icon::Group,
        order: 2,
        shortcut: Some(KeyboardShortcut::new(Modifiers::SHIFT, Key::W)),
        made: SpreadMade::NewGroup,
        ways: |input| along(input.sculpture, corners(input)),
        is_length: true,
    },
    SculptSpread {
        id: "sculpt.spread_same_group",
        label: "Group from its borders",
        help: "Makes the group larger",
        icon: Icon::Extend,
        order: 3,
        shortcut: Some(KeyboardShortcut::new(SHIFT_ALT, Key::W)),
        made: SpreadMade::SameGroup,
        ways: |input| along(input.sculpture, group(input)),
        is_length: true,
    },
];

/// The vertices of the faces where a spread starts.
///
/// # Arguments
///
/// * `input` - Where it starts.
fn corners(input: &SpreadInput) -> Vec<u32> {
    let faces = input.starts.iter();
    let vertices = faces.flat_map(|face| input.sculpture.mesh.face(*face).vertices());
    vertices.collect()
}

/// The vertices of the group where a spread starts.
///
/// # Arguments
///
/// * `input` - Where it starts.
fn group(input: &SpreadInput) -> Vec<u32> {
    let SculptInput {
        mesh,
        groups,
        hidden,
        ..
    } = input.sculpture;
    let Some(group) = input.starts.first().map(|face| groups[*face as usize]) else {
        return Vec::new();
    };
    let faces = (0..).zip(groups.iter().zip(*hidden));
    let faces = faces.filter(|(_, (own, is_hidden))| **own == group && !**is_hidden);
    let vertices = faces.flat_map(|(face, _)| mesh.face(face).vertices());
    vertices.collect()
}

/// How long the shortest way along the visible faces is, to each vertex.
///
/// # Arguments
///
/// * `sculpture` - The mesh.
/// * `starts` - Where to start.
fn along(sculpture: &SculptInput, starts: Vec<u32>) -> Vec<f32> {
    let mesh = sculpture.mesh;
    spread(sculpture, starts, |ways, corners, from, to| {
        let place = |vertex: u32| mesh.position(vertex);
        let straight = ways[from as usize] + place(from).distance(place(to));
        if corners.len() > MOST_CORNERS {
            return straight;
        }
        let others = corners.iter().filter(|other| ![from, to].contains(other));
        let known = others.filter(|other| ways[**other as usize].is_finite());
        let across = known.filter_map(|other| {
            let ends = [from, *other].map(|vertex| (place(vertex), ways[vertex as usize]));
            across(ends, place(to))
        });
        across.fold(straight, f32::min)
    })
}

/// How far a way that comes between two vertices goes to a third one, as if the surface was flat there. `None` if the
/// way does not come between them.
///
/// # Arguments
///
/// * `a` - The first vertex.
/// * `way_a` - How far it is from the start.
/// * `b` - The second one.
/// * `way_b` - How far it is from the start.
/// * `place` - The third one.
fn across([(a, way_a), (b, way_b)]: [(Vec3, f32); 2], place: Vec3) -> Option<f32> {
    let length = a.distance(b);
    let axis = (b - a).try_normalize()?;
    let along = (way_a * way_a - way_b * way_b + length * length) / (2.0 * length);
    let below = (way_a * way_a - along * along).max(0.0).sqrt();
    let to = place - a;
    let ahead = to.dot(axis);
    let above = (to - axis * ahead).length();
    let height = below + above;
    if height <= 0.0 {
        return None;
    }
    let crossed = along + (ahead - along) * below / height;
    (0.0..=length)
        .contains(&crossed)
        .then(|| (ahead - along).hypot(height))
}

/// How much the surface turns on the way to each vertex where it turns the least, in radians.
///
/// # Arguments
///
/// * `input` - Where to start.
fn turns(input: &SpreadInput) -> Vec<f32> {
    let SculptInput { mesh, topology, .. } = *input.sculpture;
    let normals = in_parallel(mesh.count(Domain::Vertex), |vertex| {
        let faces = topology.vertex_faces(vertex as u32);
        let sum: Vec3 = faces.map(|face| mesh.face_normal(face)).sum();
        sum.normalize_or_zero()
    });
    let normal = |vertex: u32| normals[vertex as usize];
    spread(input.sculpture, corners(input), |ways, _, from, to| {
        let ends = [normal(from), normal(to)];
        let turn = match ends.contains(&Vec3::ZERO) {
            true => 0.0,
            false => ends[0].angle_between(ends[1]),
        };
        ways[from as usize] + turn
    })
}

/// The vertices beside those whose way is known.
struct Found {
    /// The shortest way to each vertex until now.
    ways: Vec<f32>,
    /// The closest one first. The bits of a way are in the same order as the ways.
    waiting: BinaryHeap<Reverse<(u32, u32)>>,
}

impl Found {
    /// Keeps a way to a vertex if there is no shorter one.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `way` - How far it is.
    fn add(&mut self, vertex: u32, way: f32) {
        let shortest = &mut self.ways[vertex as usize];
        if way < *shortest {
            *shortest = way;
            self.waiting.push(Reverse((way.to_bits(), vertex)));
        }
    }
}

/// Goes from vertex to vertex across the visible faces, always from the closest one. Gives how far each one is, which is
/// infinite where nothing leads.
///
/// # Arguments
///
/// * `sculpture` - The mesh.
/// * `starts` - Where to start.
/// * `way` - How far a vertex is for one that is beside, from what is known, the corners of the face, the one that is
///   reached and the other one.
fn spread(
    sculpture: &SculptInput,
    starts: Vec<u32>,
    way: impl Fn(&[f32], &[u32], u32, u32) -> f32,
) -> Vec<f32> {
    let SculptInput {
        mesh,
        topology,
        hidden,
        ..
    } = *sculpture;
    let count = mesh.count(Domain::Vertex);
    let mut known = vec![f32::INFINITY; count];
    let mut found = Found {
        ways: known.clone(),
        waiting: BinaryHeap::new(),
    };
    for start in starts {
        found.add(start, 0.0);
    }
    let mut corners = Vec::new();
    while let Some(Reverse((bits, vertex))) = found.waiting.pop() {
        if known[vertex as usize].is_finite() {
            continue;
        }
        known[vertex as usize] = f32::from_bits(bits);
        let faces = topology.vertex_faces(vertex);
        for face in faces.filter(|face| !hidden[*face as usize]) {
            corners.clear();
            corners.extend(mesh.face(face).vertices());
            let next = corners.iter();
            for next in next.filter(|next| known[**next as usize].is_infinite()) {
                found.add(*next, way(&known, &corners, vertex, *next));
            }
        }
    }
    known
}
