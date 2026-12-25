use crate::quadric::Quadric;
use edit_mesh_types::{
    Attribute, Domain, EditMesh, MeshBuilder, Mix, Topology, names, triangulate,
};
use glam::DVec3;
use mesh_tools_types::FaceMerger;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// How much an edge that has to stay in place counts, next to the surface around it.
const BORDER: f64 = 100.0;
/// Prefers short edges where the surface is flat, so that triangles do not become thin.
const LENGTH: f64 = 1e-6;
/// The lowest cosine between a triangle before and after a change.
const LARGEST_TURN: f64 = 0.2;
/// The lowest cosine between triangles that become the face they come from again.
const FLAT: f64 = 0.9998;
/// Elements that count less than this in a mix are left out.
const SMALLEST_PART: f32 = 1e-4;

/// Removes the edges that change the shape the least until there are few enough triangles.
///
/// # Arguments
///
/// * `mesh` - The one to change.
/// * `ratio` - How many triangles are left, from 0 to 1.
/// * `triangulate` - Whether faces with more sides are cut even where nothing changed.
pub fn collapse(mesh: &EditMesh, ratio: f32, triangulate: bool) -> EditMesh {
    if ratio >= 1.0 && !triangulate {
        return mesh.clone();
    }
    let mut surface = Surface::new(mesh);
    let wanted = (surface.triangles.len() as f64 * f64::from(ratio)).round() as usize;
    surface.reduce(wanted);
    surface.finish(triangulate)
}

#[derive(Clone)]
struct Triangle {
    vertices: [u32; 3],
    /// Where the attributes of each corner are, see [`Surface::corners`].
    corners: [u32; 3],
    /// The one of the mesh that it is a part of.
    face: u32,
    is_alive: bool,
}

/// The triangles of a mesh while edges are removed.
struct Surface<'a> {
    mesh: &'a EditMesh,
    positions: Vec<DVec3>,
    quadrics: Vec<Quadric>,
    vertices: Vec<Mix>,
    /// The vertex that each one became.
    owners: Vec<u32>,
    /// Those around each vertex.
    around: Vec<Vec<u32>>,
    triangles: Vec<Triangle>,
    /// What corners are made from. Those of a vertex share one if their attributes are the
    /// same, so that they also change together.
    corners: Vec<Mix>,
    /// The one of `corners` that each one became.
    corner_owners: Vec<u32>,
    /// The one of the mesh that each edge comes from, by its ends.
    edges: HashMap<[u32; 2], u32>,
    /// Whether each edge of the mesh has to stay in place.
    is_border: Vec<bool>,
    /// Whether a triangle of each face of the mesh changed.
    is_changed: Vec<bool>,
    alive: usize,
}

/// An edge that could be removed.
struct Candidate {
    error: f64,
    ends: [u32; 2],
    /// How many times each end had changed when the error was computed.
    versions: [u32; 2],
    place: DVec3,
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Candidate {}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        let errors = other.error.total_cmp(&self.error);
        errors.then_with(|| other.ends.cmp(&self.ends))
    }
}

impl<'a> Surface<'a> {
    /// Cuts the faces in triangles, and measures what each vertex has to stay close to.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one to change.
    fn new(mesh: &'a EditMesh) -> Self {
        let topology = Topology::new(mesh);
        let vertices = mesh.count(Domain::Vertex);
        let (corners, corner_of) = shared_corners(mesh, &topology);
        let mut surface = Self {
            mesh,
            positions: mesh.positions().iter().map(|it| it.as_dvec3()).collect(),
            quadrics: vec![Quadric::default(); vertices],
            vertices: (0..vertices as u32).map(Mix::copy).collect(),
            owners: (0..vertices as u32).collect(),
            around: vec![Vec::new(); vertices],
            triangles: triangles(mesh, &corner_of),
            corner_owners: (0..corners.len() as u32).collect(),
            corners,
            edges: (0..)
                .zip(mesh.edges())
                .map(|(edge, ends)| (*ends, edge))
                .collect(),
            is_border: borders(mesh, &topology, &corner_of),
            is_changed: vec![false; mesh.count(Domain::Face)],
            alive: 0,
        };
        surface.alive = surface.triangles.len();
        for index in 0..surface.triangles.len() {
            surface.measure(index as u32);
        }
        surface
    }

    /// Adds a triangle to those around its vertices, with the plane where it is.
    ///
    /// # Arguments
    ///
    /// * `index` - The triangle.
    fn measure(&mut self, index: u32) {
        let vertices = self.triangles[index as usize].vertices;
        let points = vertices.map(|vertex| self.positions[vertex as usize]);
        let area = (points[1] - points[0]).cross(points[2] - points[0]);
        let normal = area.normalize_or_zero();
        let plane = Quadric::plane(normal, points[0], area.length());
        for side in 0..3 {
            let ends = [vertices[side], vertices[(side + 1) % 3]];
            self.around[ends[0] as usize].push(index);
            self.quadrics[ends[0] as usize] += plane;
            let edge = self.edges.get(&sorted(ends));
            if edge.is_none_or(|edge| !self.is_border[*edge as usize]) {
                continue;
            }
            let along = points[(side + 1) % 3] - points[side];
            let across = along.cross(normal).normalize_or_zero();
            let wall = Quadric::plane(across, points[side], along.length_squared() * BORDER);
            for end in ends {
                self.quadrics[end as usize] += wall;
            }
        }
    }

    /// Removes edges one by one.
    ///
    /// # Arguments
    ///
    /// * `wanted` - How many triangles to leave. There can be more if the shape would break.
    fn reduce(&mut self, wanted: usize) {
        let mut versions = vec![0; self.positions.len()];
        let mut edges: Vec<_> = self.triangles.iter().flat_map(sides).collect();
        edges.sort_unstable();
        edges.dedup();
        let candidates = edges
            .into_iter()
            .map(|ends| self.candidate(ends, &versions));
        let mut candidates: BinaryHeap<_> = candidates.collect();
        while self.alive > wanted {
            let Some(best) = candidates.pop() else {
                return;
            };
            let current = best.ends.map(|end| versions[end as usize]);
            if current != best.versions || !self.can_remove(&best) {
                continue;
            }
            self.remove(&best);
            let [kept, gone] = best.ends;
            versions[kept as usize] += 1;
            versions[gone as usize] += 1;
            for other in self.neighbors(kept) {
                candidates.push(self.candidate(sorted([kept, other]), &versions));
            }
        }
    }

    /// Finds the best place for the vertex that would replace an edge.
    ///
    /// # Arguments
    ///
    /// * `ends` - The vertices of the edge, the lowest one first.
    /// * `versions` - How many times each vertex changed.
    fn candidate(&self, ends: [u32; 2], versions: &[u32]) -> Candidate {
        let quadric = self.quadrics[ends[0] as usize] + self.quadrics[ends[1] as usize];
        let [a, b] = ends.map(|end| self.positions[end as usize]);
        let (middle, length) = (a.midpoint(b), a.distance(b));
        let best = quadric
            .best()
            .filter(|best| best.distance(middle) <= length);
        let place = best.unwrap_or_else(|| {
            let places = [middle, a, b].into_iter();
            let by_error =
                |one: &DVec3, other: &DVec3| quadric.error(*one).total_cmp(&quadric.error(*other));
            places.min_by(by_error).unwrap_or(middle)
        });
        Candidate {
            error: quadric.error(place) + LENGTH * length.powi(4),
            ends,
            versions: ends.map(|end| versions[end as usize]),
            place,
        }
    }

    /// Whether the surface stays a correct one without an edge: no triangle turns over, and no
    /// two parts get glued together.
    ///
    /// # Arguments
    ///
    /// * `candidate` - The edge.
    fn can_remove(&self, candidate: &Candidate) -> bool {
        let [kept, gone] = candidate.ends;
        let shared = self.around[kept as usize].iter();
        let shared = shared.filter(|it| self.triangles[**it as usize].vertices.contains(&gone));
        let others = self.neighbors(gone);
        let common = self.neighbors(kept);
        let common = common.iter().filter(|it| others.binary_search(it).is_ok());
        let touches_only_there = shared.count() == common.count();
        let joins_borders = !self.is_open([kept, gone])
            && self.is_on_open_border(kept)
            && self.is_on_open_border(gone);
        touches_only_there
            && !joins_borders
            && !self.has_same_triangle(kept, gone)
            && self.keeps_its_side(kept, gone, candidate.place)
            && self.keeps_its_side(gone, kept, candidate.place)
    }

    /// Whether two triangles would become the same one, as in a pyramid with four faces.
    ///
    /// # Arguments
    ///
    /// * `kept` - An end of the edge.
    /// * `gone` - The other end.
    fn has_same_triangle(&self, kept: u32, gone: u32) -> bool {
        let opposite = |vertex: u32, other: u32| {
            let around = self.around[vertex as usize].iter();
            let around = around.map(|index| self.triangles[*index as usize].vertices);
            let others = around.filter(move |vertices| !vertices.contains(&other));
            others.map(move |vertices| {
                let mut ends = vertices.into_iter().filter(|it| *it != vertex);
                sorted([ends.next().unwrap_or(vertex), ends.next().unwrap_or(vertex)])
            })
        };
        let known: Vec<_> = opposite(kept, gone).collect();
        opposite(gone, kept).any(|ends| known.contains(&ends))
    }

    /// Whether the triangles around a vertex still look to the same side once it moves.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The one that moves.
    /// * `other` - The other end of the edge. Triangles that have both are gone.
    /// * `place` - Where the vertex goes.
    fn keeps_its_side(&self, vertex: u32, other: u32, place: DVec3) -> bool {
        let mut around = self.around[vertex as usize].iter();
        around.all(|index| {
            let vertices = self.triangles[*index as usize].vertices;
            if vertices.contains(&other) {
                return true;
            }
            let before = vertices.map(|it| self.positions[it as usize]);
            let after = [0, 1, 2].map(|side| match vertices[side] == vertex {
                true => place,
                false => before[side],
            });
            let [before, after] = [before, after].map(|[a, b, c]| (b - a).cross(c - a));
            let is_flat = before.length_squared() == 0.0;
            is_flat || before.dot(after) > LARGEST_TURN * before.length() * after.length()
        })
    }

    /// Replaces both ends of an edge by the first one.
    ///
    /// # Arguments
    ///
    /// * `candidate` - The edge.
    fn remove(&mut self, candidate: &Candidate) {
        let [kept, gone] = candidate.ends;
        let [a, b] = candidate.ends.map(|end| self.positions[end as usize]);
        let side = b - a;
        let along = (candidate.place - a).dot(side) / side.length_squared().max(f64::MIN_POSITIVE);
        let along = along.clamp(0.0, 1.0) as f32;
        let ends = [kept, gone].map(|end| self.vertices[end as usize].clone());
        self.vertices[kept as usize] = between(ends, along);
        self.positions[kept as usize] = candidate.place;
        self.owners[gone as usize] = kept;
        let quadric = self.quadrics[gone as usize];
        self.quadrics[kept as usize] += quadric;
        self.move_edges(kept, gone);
        self.join_corners(kept, gone, along);
        let moved = std::mem::take(&mut self.around[gone as usize]);
        for index in &moved {
            let triangle = &mut self.triangles[*index as usize];
            self.is_changed[triangle.face as usize] = true;
            if triangle.vertices.contains(&kept) {
                triangle.is_alive = false;
                self.alive -= 1;
                for vertex in triangle.vertices {
                    self.around[vertex as usize].retain(|other| other != index);
                }
                continue;
            }
            let place = triangle.vertices.iter_mut().find(|it| **it == gone);
            place.into_iter().for_each(|it| *it = kept);
            self.around[kept as usize].push(*index);
        }
        for index in &self.around[kept as usize] {
            self.is_changed[self.triangles[*index as usize].face as usize] = true;
        }
    }

    /// Gives the attributes of the edges of a vertex to those of the one that replaces it. A
    /// border wins over another edge.
    ///
    /// # Arguments
    ///
    /// * `kept` - The vertex that stays.
    /// * `gone` - The one that leaves.
    fn move_edges(&mut self, kept: u32, gone: u32) {
        self.edges.remove(&sorted([kept, gone]));
        for other in self.neighbors(gone) {
            let Some(edge) = self.edges.remove(&sorted([gone, other])) else {
                continue;
            };
            let place = self.edges.entry(sorted([kept, other])).or_insert(edge);
            if self.is_border[edge as usize] && !self.is_border[*place as usize] {
                *place = edge;
            }
        }
    }

    /// Mixes the corners on both ends of an edge, on each side of it. Both become one, unless
    /// attributes that change on one end do not on the other.
    ///
    /// # Arguments
    ///
    /// * `kept` - The vertex that stays.
    /// * `gone` - The one that leaves.
    /// * `along` - Where the new vertex is between them, from 0 to 1.
    fn join_corners(&mut self, kept: u32, gone: u32, along: f32) {
        let around = self.around[gone as usize].iter();
        let pairs = around.filter_map(|index| {
            let triangle = &self.triangles[*index as usize];
            let corner = |vertex: u32| {
                let side = triangle.vertices.iter().position(|it| *it == vertex)?;
                Some(last(&self.corner_owners, triangle.corners[side]))
            };
            Some([corner(kept)?, corner(gone)?])
        });
        let mut pairs: Vec<_> = pairs.collect();
        pairs.sort_unstable();
        pairs.dedup();
        let mixes = pairs.iter().map(|pair| {
            let mixes = pair.map(|corner| self.corners[corner as usize].clone());
            between(mixes, along)
        });
        let mixes: Vec<_> = mixes.collect();
        for ([one, other], mix) in pairs.iter().zip(mixes) {
            let uses_either = |[a, b]: &&[u32; 2]| a == one || b == other;
            if pairs.iter().filter(uses_either).count() == 1 {
                self.corner_owners[*other as usize] = *one;
            }
            self.corners[*one as usize] = mix.clone();
            self.corners[*other as usize] = mix;
        }
    }

    /// The vertices at the other end of the edges of a vertex, from the lowest to the highest.
    ///
    /// # Arguments
    ///
    /// * `vertex` - One that is still there.
    fn neighbors(&self, vertex: u32) -> Vec<u32> {
        let around = self.around[vertex as usize].iter();
        let vertices = around.flat_map(|index| self.triangles[*index as usize].vertices);
        let mut neighbors: Vec<_> = vertices.filter(|other| *other != vertex).collect();
        neighbors.sort_unstable();
        neighbors.dedup();
        neighbors
    }

    /// Whether an edge does not have a triangle on each side.
    ///
    /// # Arguments
    ///
    /// * `ends` - The vertices of the edge.
    fn is_open(&self, ends: [u32; 2]) -> bool {
        let around = self.around[ends[0] as usize].iter();
        let sides = around.filter(|it| self.triangles[**it as usize].vertices.contains(&ends[1]));
        sides.count() != 2
    }

    /// Whether the surface stops at a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - One that is still there.
    fn is_on_open_border(&self, vertex: u32) -> bool {
        let neighbors = self.neighbors(vertex);
        neighbors
            .into_iter()
            .any(|other| self.is_open([vertex, other]))
    }

    /// Makes the mesh.
    ///
    /// # Arguments
    ///
    /// * `triangulate` - Whether to leave triangles where a larger face can come back.
    fn finish(self, triangulate: bool) -> EditMesh {
        let mut builder = MeshBuilder::new(self.mesh);
        let had_face = self
            .mesh
            .faces()
            .flat_map(|face| face.vertices().collect::<Vec<_>>());
        let mut is_loose = vec![true; self.positions.len()];
        had_face.for_each(|vertex| is_loose[vertex as usize] = false);
        let vertices = (0..self.positions.len()).map(|vertex| {
            let is_there = is_loose[vertex] || !self.around[vertex].is_empty();
            let place = self.positions[vertex].as_vec3();
            is_there.then(|| builder.vertex(place, self.vertices[vertex].clone()))
        });
        let vertices: Vec<_> = vertices.collect();
        for (edge, ends) in (0..).zip(self.mesh.edges()) {
            let ends = ends.map(|end| last(&self.owners, end));
            let is_last = self
                .edges
                .get(&sorted(ends))
                .is_none_or(|kept| *kept == edge);
            if let ([Some(a), Some(b)], true) = (ends.map(|end| vertices[end as usize]), is_last) {
                builder.edge([a, b], Mix::copy(edge));
            }
        }
        let mut faces = Vec::with_capacity(self.alive);
        for triangle in self.triangles.iter().filter(|triangle| triangle.is_alive) {
            let corners = [0, 1, 2].map(|side| {
                let vertex = vertices[triangle.vertices[side] as usize];
                let corner = last(&self.corner_owners, triangle.corners[side]);
                let corner = self.corners[corner as usize].clone();
                Some((vertex?, corner))
            });
            let corners = corners.into_iter().flatten();
            if builder.face(corners, Mix::copy(triangle.face)).is_some() {
                faces.push(triangle.face);
            }
        }
        let result = builder.finish();
        match triangulate {
            true => result,
            false => self.join_triangles(&result, &faces),
        }
    }

    /// Makes faces again from their triangles, if nothing changed or if they are still flat.
    ///
    /// # Arguments
    ///
    /// * `result` - The triangles.
    /// * `faces` - The face of the mesh that each triangle comes from.
    fn join_triangles(&self, result: &EditMesh, faces: &[u32]) -> EditMesh {
        let topology = Topology::new(result);
        let mut merger = FaceMerger::new(result, &topology);
        let is_inside = |edge: u32| {
            let mut sides = topology.edge_faces(edge);
            let (Some(one), Some(other)) = (sides.next(), sides.next()) else {
                return false;
            };
            let face = faces[one as usize];
            let normals = [one, other].map(|side| result.face_normal(side).as_dvec3());
            let is_flat = normals[0].dot(normals[1]) > FLAT;
            face == faces[other as usize] && (is_flat || !self.is_changed[face as usize])
        };
        for edge in 0..result.count(Domain::Edge) as u32 {
            if is_inside(edge) {
                merger.merge(edge, is_inside);
            }
        }
        merger.finish(|_, _| false)
    }
}

/// Follows what an element became, until one that did not change.
///
/// # Arguments
///
/// * `owners` - What each one became, or itself.
/// * `index` - The first element.
fn last(owners: &[u32], mut index: u32) -> u32 {
    while owners[index as usize] != index {
        index = owners[index as usize];
    }
    index
}

/// Cuts the faces of a mesh in triangles.
///
/// # Arguments
///
/// * `mesh` - The one with the faces.
/// * `corner_of` - Where the attributes of each corner are.
fn triangles(mesh: &EditMesh, corner_of: &[u32]) -> Vec<Triangle> {
    let triangles = (0..).zip(mesh.faces()).flat_map(|(face, corners)| {
        let points = corners.vertices().map(|vertex| mesh.position(vertex));
        let triangles = triangulate(&points.collect::<Vec<_>>()).into_iter();
        let start = corners.indices().start;
        triangles.map(move |sides| {
            let corners = sides.map(|side| start + side as u32);
            Triangle {
                vertices: corners.map(|corner| mesh.corner_vertex(corner)),
                corners: corners.map(|corner| corner_of[corner as usize]),
                face,
                is_alive: true,
            }
        })
    });
    triangles.collect()
}

/// Finds the corners of each vertex that have the same attributes. Returns what each group is
/// made from, and the group of each corner.
///
/// # Arguments
///
/// * `mesh` - The one with the corners.
/// * `topology` - The one of this mesh.
fn shared_corners(mesh: &EditMesh, topology: &Topology) -> (Vec<Mix>, Vec<u32>) {
    let attributes = mesh.attributes().iter();
    let attributes = attributes.filter(|attribute| attribute.domain == Domain::Corner);
    let attributes: Vec<&Attribute> = attributes.collect();
    let is_same = |one: u32, other: u32| {
        let mut attributes = attributes.iter();
        attributes.all(|attribute| attribute.values.is_same(one, other))
    };
    let mut groups = Vec::new();
    let mut group_of = vec![0; mesh.count(Domain::Corner)];
    for vertex in 0..mesh.count(Domain::Vertex) as u32 {
        let first = groups.len();
        for corner in topology.vertex_corners(vertex) {
            let mut known = groups[first..].iter();
            let known = known.position(|other| is_same(*corner, *other));
            let group = first + known.unwrap_or(groups.len() - first);
            if group == groups.len() {
                groups.push(*corner);
            }
            group_of[*corner as usize] = group as u32;
        }
    }
    (groups.into_iter().map(Mix::copy).collect(), group_of)
}

/// Whether each edge can be seen on the surface: it is where the surface stops, where the user
/// marked it, or where the attributes or the material change.
///
/// # Arguments
///
/// * `mesh` - The one with the edges.
/// * `topology` - The one of this mesh.
/// * `corner_of` - Where the attributes of each corner are.
fn borders(mesh: &EditMesh, topology: &Topology, corner_of: &[u32]) -> Vec<bool> {
    let marks = [names::SEAM, names::SHARP];
    let marks = marks.map(|name| mesh.values::<bool>(Domain::Edge, name));
    let is_border = |edge: u32| {
        let [one, other] = *topology.edge_corners(edge) else {
            return true;
        };
        let ends = |corner: u32, is_turned: bool| {
            let ends = [corner, topology.next(corner)].map(|it| corner_of[it as usize]);
            if is_turned { [ends[1], ends[0]] } else { ends }
        };
        let is_turned = mesh.corner_vertex(one) != mesh.corner_vertex(other);
        let materials = [one, other].map(|it| mesh.face_material(topology.corner_face(it)));
        materials[0] != materials[1]
            || ends(one, false) != ends(other, is_turned)
            || marks.iter().flatten().any(|marks| marks[edge as usize])
    };
    (0..mesh.count(Domain::Edge) as u32)
        .map(is_border)
        .collect()
}

/// The edges of a triangle.
///
/// # Arguments
///
/// * `triangle` - The one with the edges.
fn sides(triangle: &Triangle) -> [[u32; 2]; 3] {
    let [a, b, c] = triangle.vertices;
    [sorted([a, b]), sorted([b, c]), sorted([c, a])]
}

/// Puts the lowest vertex first.
///
/// # Arguments
///
/// * `ends` - The vertices of an edge.
fn sorted(ends: [u32; 2]) -> [u32; 2] {
    [ends[0].min(ends[1]), ends[0].max(ends[1])]
}

/// Mixes two mixes, without the parts that count almost nothing: there would be more and more of
/// them.
///
/// # Arguments
///
/// * `mixes` - Both of them.
/// * `along` - From the first one, 0, to the second one, 1.
fn between(mixes: [Mix; 2], along: f32) -> Mix {
    let [one, other] = mixes;
    if one == other {
        return one;
    }
    let mix = Mix::blend([(one, 1.0 - along), (other, along)]);
    let parts = mix.parts().filter(|(_, weight)| *weight >= SMALLEST_PART);
    Mix::weighted(parts.collect::<Vec<_>>())
}
