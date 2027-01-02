use crate::common::{selected, with_selection};
use crate::cut::MAX_CUTS;
use crate::fill::{is_face, rings, turned_like_neighbors};
use crate::loops::chain::chains;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST, MeshBuilder, Mix, Topology, newell_normal};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, merge};
use modeling_types::{Operation, OperationError};
use std::collections::HashSet;

/// Links two lines of edges by faces, like the two ends of a tunnel.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.bridge")]
pub struct Bridge {
    /// Turns one of the lines by this many vertices.
    pub twist: i32,
    /// How many lines there are between both.
    pub cuts: u32,
    /// How much the faces between them leave each line straight out, then turn to the other one: 0 for the shortest
    /// way.
    pub smoothness: f32,
    /// Makes a single line of both, instead of faces between them.
    pub merges: bool,
    /// Where this line is, from 0 for the first one to 1 for the other.
    pub merges_at: f32,
}

impl Default for Bridge {
    fn default() -> Self {
        Self {
            twist: 0,
            cuts: 0,
            smoothness: 0.0,
            merges: false,
            merges_at: 0.5,
        }
    }
}

impl Operation for Bridge {
    /// The selected faces, at the ends of the tunnel, are removed.
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let has_faces = selection.faces.contains(&true);
        let opened = has_faces.then(|| Opened::new(mesh, &topology, &selection.faces));
        let (mesh, topology, selection) = match &opened {
            Some(opened) => {
                let mesh = &opened.mesh;
                (mesh, Topology::new(mesh), Selection::of(mesh))
            }
            None => (mesh, topology, selection),
        };
        let lines = Lines::of(mesh, &topology, &selection);
        let lines = lines.ok_or_else(|| OperationError::new("select two lines of edges"))?;
        let [first, second] = &lines.vertices;
        if first.len() != second.len() {
            return Err(OperationError::new("both lines need as many vertices"));
        }
        let mut first = first.clone();
        let mut second = match lines.are_closed {
            true => self.facing(mesh, &topology, &first, second),
            false => self.along(mesh, &first, second),
        };
        let votes = [&first, &second].map(|line| with_its_faces(mesh, &topology, line));
        let is_turned = match opened.as_ref().filter(|_| votes == [0, 0]) {
            Some(opened) => opened.is_turned(&first, &second),
            None => votes[0] == 0 && votes[1] < 0,
        };
        if is_turned {
            first.reverse();
            second.reverse();
        }
        if self.merges {
            return Ok(self.merged(mesh, &first, &second));
        }
        let cuts = self.cuts.min(MAX_CUTS);
        if (first.len() * (cuts as usize + 1)).saturating_add(mesh.count(Domain::Face)) > LARGEST {
            return Err(OperationError::too_large());
        }
        let lines = Lines {
            vertices: [first, second],
            ..lines
        };
        self.linked(mesh, &topology, &lines, cuts)
    }
}

impl Bridge {
    /// The mesh where both lines are a single one, which is selected.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `first` - The vertices of the first line.
    /// * `second` - Those of the second line that go with them.
    fn merged(&self, mesh: &EditMesh, first: &[u32], second: &[u32]) -> EditMesh {
        let part = self.merges_at.clamp(0.0, 1.0);
        let pairs = first.iter().zip(second);
        let groups = pairs.map(|(a, b)| {
            let place = mesh.position(*a).lerp(mesh.position(*b), part);
            (vec![*a, *b], place)
        });
        let groups: Vec<_> = groups.collect();
        let mut marked = mesh.clone();
        let line: HashSet<_> = first.iter().chain(second).copied().collect();
        Selection::of_vertices(mesh, |vertex| line.contains(&vertex)).write(&mut marked);
        let merged = merge(&marked, &groups);
        let vertices = Selection::of(&merged).vertices;
        let selection = Selection::of_vertices(&merged, |vertex| vertices[vertex as usize]);
        with_selection(merged, &selection)
    }

    /// The mesh with faces from a line to the other one, which are selected.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `ends` - Both lines, where the vertices that go together have the same position.
    /// * `cuts` - How many lines to add between them.
    ///
    /// # Errors
    ///
    /// Fails if faces link them already.
    fn linked(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        ends: &Lines,
        cuts: u32,
    ) -> Result<EditMesh, OperationError> {
        let [first, second] = &ends.vertices;
        let mut builder = MeshBuilder::new(mesh);
        builder.copy_all(|position| position);
        let ways = ways_out(mesh, topology, first, second);
        let count = first.len();
        let mut lines = vec![first.to_vec()];
        for cut in 1..=cuts {
            let part = cut as f32 / (cuts + 1) as f32;
            let line = first.iter().zip(second).map(|(a, b)| {
                let ends = [*a, *b].map(|end| mesh.position(end));
                let place = between(ends, ways, part, self.smoothness);
                builder.vertex(place, Mix::between(*a, *b, part))
            });
            lines.push(line.collect::<Vec<_>>());
        }
        lines.push(second.to_vec());
        let corner = |vertex: u32| topology.vertex_corners(vertex).first().copied();
        let mix = |side: usize, part: f32| {
            let [a, b] = [first[side], second[side]].map(corner);
            let mixes = [(a, 1.0 - part), (b, part)];
            let known = mixes.into_iter().filter(|(_, weight)| *weight > 0.0);
            Mix::weighted(known.filter_map(|(corner, weight)| Some((corner?, weight))))
        };
        let mut new = Vec::new();
        for (step, pair) in lines.windows(2).enumerate() {
            let parts = [step, step + 1].map(|line| line as f32 / (cuts + 1) as f32);
            for side in 0..if ends.are_closed { count } else { count - 1 } {
                let next = (side + 1) % count;
                let corners = [first[side], first[next], second[next], second[side]];
                if cuts == 0 && is_face(mesh, topology, &corners) {
                    continue;
                }
                let ring = [
                    (pair[0][side], mix(side, parts[0])),
                    (pair[0][next], mix(next, parts[0])),
                    (pair[1][next], mix(next, parts[1])),
                    (pair[1][side], mix(side, parts[1])),
                ];
                new.extend(builder.face(ring, Mix::nothing()));
            }
        }
        if new.is_empty() {
            return Err(OperationError::new("both lines are linked already"));
        }
        let new: HashSet<_> = new.into_iter().collect();
        let mesh = builder.finish();
        let selection = Selection::of_faces(&mesh, |face| new.contains(&face));
        Ok(with_selection(mesh, &selection))
    }

    /// The second line, in the order that makes the shortest links, then turned by
    /// `twist` vertices. The distance between both lines does not count, so that two of
    /// them around the same axis are easy to match. When both have faces, it goes the way that lets the new faces look to
    /// the same side as all of them.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `first` - The vertices of the first line.
    /// * `second` - The vertices of the second line. There are as many.
    fn facing(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        first: &[u32],
        second: &[u32],
    ) -> Vec<u32> {
        let count = second.len();
        let mut reversed = second.to_vec();
        reversed.reverse();
        let middle = |ring: &[u32]| {
            let sum: Vec3 = ring.iter().map(|vertex| mesh.position(*vertex)).sum();
            sum / ring.len() as f32
        };
        let moved = middle(first) - middle(second);
        let length = |ring: &[u32], start: usize| {
            let links = first.iter().enumerate().map(|(index, vertex)| {
                let other = mesh.position(ring[(index + start) % count]) + moved;
                mesh.position(*vertex).distance_squared(other)
            });
            links.sum::<f32>()
        };
        let votes = [first, second].map(|ring| with_its_faces(mesh, topology, ring).signum());
        let is_allowed = |is_turned: bool| match votes[0] * votes[1] {
            0 => true,
            agree => is_turned == (agree > 0),
        };
        let choices = [(second, false), (&reversed[..], true)].into_iter();
        let choices = choices.filter(|(_, is_turned)| is_allowed(*is_turned));
        let choices = choices.map(|(ring, _)| ring);
        let choices = choices.flat_map(|ring| (0..count).map(move |start| (ring, start)));
        let best = choices.min_by(|a, b| length(a.0, a.1).total_cmp(&length(b.0, b.1)));
        let (ring, start) = best.expect("a line has vertices");
        let start = start + self.twist.rem_euclid(count as i32) as usize;
        (0..count)
            .map(|index| ring[(index + start) % count])
            .collect()
    }

    /// The second line when both are open, from the end that is the closest to the start of the first one. `twist`
    /// turns it the other way.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `first` - The vertices of the first line.
    /// * `second` - The vertices of the second line. There are as many.
    fn along(&self, mesh: &EditMesh, first: &[u32], second: &[u32]) -> Vec<u32> {
        let mut reversed = second.to_vec();
        reversed.reverse();
        let length = |line: &[u32]| {
            let pairs = first.iter().zip(line);
            let lengths = pairs.map(|(a, b)| mesh.position(*a).distance(mesh.position(*b)));
            lengths.sum::<f32>()
        };
        let is_turned = length(&reversed) < length(second);
        match is_turned != (self.twist % 2 != 0) {
            true => reversed,
            false => second.to_vec(),
        }
    }
}

/// A mesh whose selected faces are gone. The edges and the vertices around them stay, even without any other face.
struct Opened {
    mesh: EditMesh,
    /// The ends of the sides of the faces that are gone, in the order that they had there.
    sides: HashSet<[u32; 2]>,
}

impl Opened {
    /// Takes faces away.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `faces` - Whether each face goes.
    fn new(mesh: &EditMesh, topology: &Topology, faces: &[bool]) -> Self {
        let is_inside = |edge: u32| {
            let mut around = topology.edge_faces(edge);
            topology.edge_corners(edge).len() > 1 && around.all(|face| faces[face as usize])
        };
        let mut builder = MeshBuilder::new(mesh);
        let vertices = (0..mesh.count(Domain::Vertex) as u32).map(|vertex| {
            let edges = topology.vertex_edges(vertex);
            let is_gone = !edges.is_empty() && edges.iter().all(|edge| is_inside(*edge));
            (!is_gone).then(|| builder.copy_vertex(vertex))
        });
        let vertices: Vec<_> = vertices.collect();
        let place = |vertex: u32| vertices[vertex as usize].expect("an edge that stays has it");
        for (edge, ends) in (0..).zip(mesh.edges()) {
            if !is_inside(edge) {
                builder.edge(ends.map(place), Mix::copy(edge));
            }
        }
        let mut sides = HashSet::new();
        for (index, face) in (0..).zip(mesh.faces()) {
            if !faces[index as usize] {
                builder.copy_face(index, place);
                continue;
            }
            let corners = face.indices().zip(face.edges());
            let around = corners.filter(|(_, edge)| !is_inside(*edge));
            sides.extend(around.map(|(corner, _)| {
                [corner, topology.next(corner)].map(|it| place(mesh.corner_vertex(it)))
            }));
        }
        Self {
            mesh: builder.finish(),
            sides,
        }
    }

    /// Whether both lines have to go the other way for the new faces to look where those that are gone did. If these do not
    /// agree, the new faces look out of the tunnel.
    ///
    /// # Arguments
    ///
    /// * `first` - The vertices of the first line, that new faces follow.
    /// * `second` - Those of the second line that go with them.
    fn is_turned(&self, first: &[u32], second: &[u32]) -> bool {
        let along = |line: &[u32]| {
            let votes = line.windows(2).map(|ends| {
                let has_side = |ends| i32::from(self.sides.contains(&ends));
                has_side([ends[0], ends[1]]) - has_side([ends[1], ends[0]])
            });
            votes.sum::<i32>()
        };
        let votes = along(first).signum() - along(second).signum();
        if votes != 0 {
            return votes < 0;
        }
        let places = |line: &[u32]| line.iter().map(|it| self.mesh.position(*it)).collect();
        let [first, second]: [Vec<Vec3>; 2] = [first, second].map(places);
        let middle = |places: &[Vec3]| places.iter().sum::<Vec3>() / places.len() as f32;
        let across = middle(&second) - middle(&first);
        newell_normal(first.iter().copied()).dot(across) < 0.0
    }
}

/// Two lines of edges to link.
struct Lines {
    vertices: [Vec<u32>; 2],
    are_closed: bool,
}

impl Lines {
    /// The selected lines, the first one in the order that new faces need. `None` if there are not two.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `selection` - What is selected.
    fn of(mesh: &EditMesh, topology: &Topology, selection: &Selection) -> Option<Self> {
        let closed = rings(mesh, topology, selection);
        if let Ok([first, second]) = <[_; 2]>::try_from(closed) {
            return Some(Self {
                vertices: [turned_like_neighbors(mesh, topology, first), second],
                are_closed: true,
            });
        }
        let has_room =
            |edge: u32| selection.edges[edge as usize] && topology.edge_corners(edge).len() < 2;
        let lines = chains(mesh, topology, has_room);
        let [first, second] = <[_; 2]>::try_from(lines).ok()?;
        let mut vertices = [first.vertices, second.vertices];
        if with_its_faces(mesh, topology, &vertices[0]) > 0 {
            vertices[0].reverse();
        }
        (!first.is_closed && !second.is_closed).then_some(Self {
            vertices,
            are_closed: false,
        })
    }
}

/// How many edges of a line go the same way as the side of a face, less those that go the other way. New faces on the
/// line have to go the other way.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `line` - The vertices of the line.
fn with_its_faces(mesh: &EditMesh, topology: &Topology, line: &[u32]) -> i32 {
    let has_side = |from: u32, to: u32| {
        let corners = topology.vertex_corners(from).iter();
        let mut next = corners.map(|corner| mesh.corner_vertex(topology.next(*corner)));
        i32::from(next.any(|vertex| vertex == to))
    };
    let votes = line
        .windows(2)
        .map(|ends| has_side(ends[0], ends[1]) - has_side(ends[1], ends[0]));
    votes.sum()
}

/// Where faces go out of two lines to link them: out of the first one, then into the other one.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `first` - The vertices of the first line.
/// * `second` - Those of the second line.
fn ways_out(mesh: &EditMesh, topology: &Topology, first: &[u32], second: &[u32]) -> [Vec3; 2] {
    let middle = |line: &[u32]| {
        let sum: Vec3 = line.iter().map(|it| mesh.position(*it)).sum();
        sum / line.len() as f32
    };
    let across = (middle(second) - middle(first)).normalize_or_zero();
    let out = way_out(mesh, topology, first, across);
    [out, -way_out(mesh, topology, second, -across)]
}

/// Where a surface would go on after a line. It goes on from the faces that stop there. When they are all around it,
/// as around a hole, it goes straight out of them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `line` - The vertices of the line.
/// * `across` - The direction to the other line, of length 1.
fn way_out(mesh: &EditMesh, topology: &Topology, line: &[u32], across: Vec3) -> Vec3 {
    /// Less than this, as a cosine, is no direction.
    const LEAST: f32 = 0.1;
    let on_line: HashSet<_> = line.iter().copied().collect();
    let corners = line
        .iter()
        .flat_map(|vertex| topology.vertex_corners(*vertex));
    let sides = corners.filter(|corner| {
        let is_border = topology.edge_corners(mesh.corner_edge(**corner)).len() == 1;
        is_border && on_line.contains(&mesh.corner_vertex(topology.next(**corner)))
    });
    let sides = sides.map(|corner| {
        let ends =
            [*corner, topology.next(*corner)].map(|it| mesh.position(mesh.corner_vertex(it)));
        let normal = mesh.face_normal(topology.corner_face(*corner));
        ((ends[1] - ends[0]).cross(normal), normal)
    });
    let sides: Vec<_> = sides.collect();
    let sum: Vec3 = sides.iter().map(|(out, _)| out).sum();
    let length: f32 = sides.iter().map(|(out, _)| out.length()).sum();
    if sum.length() > length * LEAST && length > 0.0 {
        return sum.normalize_or_zero();
    }
    let places: Vec<_> = line.iter().map(|it| mesh.position(*it)).collect();
    let normal = newell_normal(places.iter().copied()).normalize_or(across);
    let looks: Vec3 = sides.iter().map(|(_, normal)| normal).sum();
    let faced = match normal.dot(across).abs() > LEAST {
        true => across,
        false => looks,
    };
    if normal.dot(faced) < 0.0 {
        -normal
    } else {
        normal
    }
}

/// A point between two others, on a curve that leaves both along a direction.
///
/// # Arguments
///
/// * `ends` - The points.
/// * `ways` - The directions, of length 1.
/// * `part` - How far it is from the first one, from 0 to 1.
/// * `smoothness` - 0 for a straight line, and 1 for the whole curve.
fn between(ends: [Vec3; 2], ways: [Vec3; 2], part: f32, smoothness: f32) -> Vec3 {
    let [a, b] = ends;
    let [out, into] = ways.map(|way| way * a.distance(b));
    let (square, cube) = (part * part, part * part * part);
    let arrives = 3.0 * square - 2.0 * cube;
    let curved = a.lerp(b, arrives) + out * (cube - 2.0 * square + part) + into * (cube - square);
    a.lerp(b, part).lerp(curved, smoothness)
}
