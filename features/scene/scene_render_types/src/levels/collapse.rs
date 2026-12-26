use super::closest::{Triangle, closest};
use bytemuck::bytes_of;
use glam::{Vec2, Vec3};
use scene_types::{Mesh, Vertex};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::hash::Hash;
use std::sync::atomic::{AtomicBool, Ordering as Memory};

/// The lowest cosine between a triangle and the one of the mesh that it comes from.
const LARGEST_TURN: f32 = 0.7;
/// A place with more triangles stays, and no other one becomes it: to look at each of its neighbors would be long.
const MOST_TRIANGLES: usize = 64;
/// How much a normal that turns counts, next to a surface that moves by the length of the edge.
const SHADING: f32 = 0.25;
/// The same for a color that becomes its opposite.
const COLORING: f32 = 0.5;
/// Prefers short edges where nothing changes, so that triangles do not become thin.
const LENGTH: f32 = 1e-4;

/// The triangles of a mesh while vertices are removed.
///
/// Vertices never move and none is added, so every version of the mesh can use the same ones. A
/// place can have several vertices, where the normal or the texture is cut. All of those leave
/// together, each one for a vertex that is on its side of the cut.
pub struct Surface<'a> {
    vertices: &'a [Vertex],
    /// The place of each vertex.
    place_of: Vec<u32>,
    /// The triangles around each place.
    around: Vec<Vec<u32>>,
    triangles: Vec<Face>,
    alive: usize,
    /// Each place at most once.
    candidates: BinaryHeap<Candidate>,
    is_candidate: Vec<bool>,
    /// The largest one until now.
    error: f32,
}

struct Face {
    vertices: [u32; 3],
    /// Where the triangle of the mesh looked.
    normal: Vec3,
    /// How far the mesh is from it.
    error: f32,
    is_alive: bool,
}

/// A place that could become one of its neighbors.
#[derive(Clone, Copy, PartialEq)]
struct Candidate {
    /// How much the mesh would change, the last time that it was measured.
    cost: f32,
    gone: u32,
}

/// What happens to a place that leaves.
struct Move {
    cost: f32,
    /// How far from the mesh the triangles around it would be.
    error: f32,
    /// The place that it becomes.
    kept: u32,
    /// The vertex that each of its vertices becomes.
    vertices: Vec<[u32; 2]>,
}

impl Eq for Candidate {}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Candidate {
    /// The best one is the greatest.
    fn cmp(&self, other: &Self) -> Ordering {
        let costs = other.cost.total_cmp(&self.cost);
        costs.then_with(|| other.gone.cmp(&self.gone))
    }
}

impl<'a> Surface<'a> {
    /// Finds which vertices are at the same place, and the triangles around each place.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &'a Mesh) -> Self {
        let vertices = mesh.vertices();
        let same = first_of_each(vertices.iter().map(|vertex| vertex_bytes(*vertex)));
        let place_of = first_of_each(vertices.iter().map(|it| position_bits(it.position)));
        let mut surface = Self {
            vertices,
            around: vec![Vec::new(); vertices.len()],
            triangles: Vec::with_capacity(mesh.indices().len() / 3),
            alive: 0,
            candidates: BinaryHeap::new(),
            is_candidate: vec![false; vertices.len()],
            place_of,
            error: 0.0,
        };
        for corners in mesh.indices().chunks_exact(3) {
            surface.add([corners[0], corners[1], corners[2]].map(|index| same[index as usize]));
        }
        for place in 0..vertices.len() as u32 {
            surface.add_candidate(place);
        }
        surface
    }

    /// How many triangles are left.
    pub fn count(&self) -> usize {
        self.alive
    }

    /// How far what is left is from the mesh, more or less.
    pub fn error(&self) -> f32 {
        self.error
    }

    /// The triangles that are left, as vertices of the mesh.
    pub fn indices(&self) -> Vec<u32> {
        let alive = self.triangles.iter().filter(|it| it.is_alive);
        alive.flat_map(|triangle| triangle.vertices).collect()
    }

    /// Removes vertices one by one, those that change the surface the least first.
    ///
    /// The candidates are only measured again once they come first, because most of what is around a place changes
    /// several times before.
    ///
    /// # Arguments
    ///
    /// * `wanted` - How many triangles to leave. There can be more if the surface would break.
    /// * `is_stopped` - Once it is on, nothing more is removed.
    pub fn reduce(&mut self, wanted: usize, is_stopped: &AtomicBool) {
        while self.alive > wanted && !is_stopped.load(Memory::Relaxed) {
            let Some(Candidate { gone, .. }) = self.candidates.pop() else {
                return;
            };
            self.is_candidate[gone as usize] = false;
            let Some(best) = self.best_move(gone) else {
                continue;
            };
            let cost = best.cost;
            let again = Candidate { cost, gone };
            if self.candidates.peek().is_some_and(|next| *next > again) {
                self.is_candidate[gone as usize] = true;
                self.candidates.push(again);
                continue;
            }
            self.error = self.error.max(best.error);
            self.remove(gone, &best);
        }
    }

    /// Adds a triangle of the mesh. One without a surface is left out.
    ///
    /// # Arguments
    ///
    /// * `vertices` - Its corners.
    fn add(&mut self, vertices: [u32; 3]) {
        let normal = normal(vertices.map(|vertex| self.position(vertex)));
        if normal == Vec3::ZERO {
            return;
        }
        let index = self.triangles.len() as u32;
        self.triangles.push(Face {
            vertices,
            normal,
            error: 0.0,
            is_alive: true,
        });
        self.alive += 1;
        for corner in self.corners(index) {
            self.around[corner as usize].push(index);
        }
    }

    /// Where a vertex or a place is. A place has the number of its first vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - Its number.
    fn position(&self, vertex: u32) -> Vec3 {
        self.vertices[vertex as usize].position.into()
    }

    /// The places of the corners of a triangle.
    ///
    /// # Arguments
    ///
    /// * `index` - The triangle.
    fn corners(&self, index: u32) -> [u32; 3] {
        let vertices = self.triangles[index as usize].vertices;
        vertices.map(|vertex| self.place_of[vertex as usize])
    }

    /// Adds a place to the candidates, if it is not there yet. It is measured once it comes first.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place.
    fn add_candidate(&mut self, gone: u32) {
        let count = self.around[gone as usize].len();
        if self.is_candidate[gone as usize] || count == 0 || count > MOST_TRIANGLES {
            return;
        }
        self.is_candidate[gone as usize] = true;
        self.candidates.push(Candidate { cost: 0.0, gone });
    }

    /// The smallest change that makes a place become one of its neighbors. `None` if it has to stay.
    ///
    /// The errors of before go in any direction, so they add up as the sides of a right angle do.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place.
    fn best_move(&self, gone: u32) -> Option<Move> {
        let neighbors = self.neighbors(gone);
        let errors = self.around[gone as usize].iter();
        let errors = errors.map(|index| self.triangles[*index as usize].error);
        let before = errors.fold(0.0, f32::max);
        let mut best: Option<Move> = None;
        let has_few = |place: u32| self.around[place as usize].len() <= MOST_TRIANGLES;
        for (kept, _) in neighbors.iter().filter(|(place, _)| has_few(*place)) {
            let Some(vertices) = self.vertices_after(gone, *kept) else {
                continue;
            };
            if !self.keeps_its_sides(gone, *kept) || !self.stays_a_surface(&neighbors, *kept) {
                continue;
            }
            let most = best.as_ref().map_or(f32::INFINITY, |best| best.cost);
            let error = before.hypot(self.change(gone, *kept, &vertices, most));
            let length = self.position(gone).distance(self.position(*kept));
            let cost = error + LENGTH * length;
            if cost.is_finite() && best.as_ref().is_none_or(|best| cost < best.cost) {
                best = Some(Move {
                    cost,
                    error,
                    kept: *kept,
                    vertices,
                });
            }
        }
        best
    }

    /// Which vertex each one of a place becomes. `None` if the texture or a sharp edge would break.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place that leaves.
    /// * `kept` - The one that it becomes.
    fn vertices_after(&self, gone: u32, kept: u32) -> Option<Vec<[u32; 2]>> {
        let around = &self.around[gone as usize];
        let mut moves: Vec<[u32; 2]> = Vec::with_capacity(2);
        for index in around {
            let Some(to) = self.vertex_at(*index, kept) else {
                continue;
            };
            let from = self.vertex_at(*index, gone)?;
            match moves.iter().find(|[other, _]| *other == from) {
                Some([_, known]) if *known != to => return None,
                Some(_) => (),
                None => moves.push([from, to]),
            }
        }
        let has_move = |index: &u32| {
            let vertex = self.vertex_at(*index, gone);
            moves.iter().any(|[from, _]| Some(*from) == vertex)
        };
        around.iter().all(has_move).then_some(moves)
    }

    /// The vertex that a triangle has at a place.
    ///
    /// # Arguments
    ///
    /// * `index` - The triangle.
    /// * `place` - The place.
    fn vertex_at(&self, index: u32, place: u32) -> Option<u32> {
        let mut vertices = self.triangles[index as usize].vertices.into_iter();
        vertices.find(|vertex| self.place_of[*vertex as usize] == place)
    }

    /// Whether no part gets glued to another one, or closes a hole.
    ///
    /// # Arguments
    ///
    /// * `neighbors` - Those of the place that leaves.
    /// * `kept` - The one that it becomes.
    fn stays_a_surface(&self, neighbors: &[(u32, usize)], kept: u32) -> bool {
        let is_open = neighbors.iter().any(|(_, count)| *count == 1);
        let is_simple = neighbors.iter().all(|(_, count)| *count <= 2);
        let shared = neighbors.iter().find(|(place, _)| *place == kept);
        let shared = shared.map_or(0, |(_, count)| *count);
        let others = self.neighbors(kept);
        let is_common = |place| others.binary_search_by_key(&place, |(it, _)| *it).is_ok();
        let common = neighbors.iter().filter(|(place, _)| is_common(*place));
        is_simple && common.count() == shared && (!is_open || shared == 1)
    }

    /// The places around another one in order, with how many triangles have both.
    ///
    /// # Arguments
    ///
    /// * `place` - The one in the middle.
    fn neighbors(&self, place: u32) -> Vec<(u32, usize)> {
        let around = self.around[place as usize].iter();
        let corners = around.flat_map(|index| self.corners(*index));
        let mut all: Vec<_> = corners.filter(|corner| *corner != place).collect();
        all.sort_unstable();
        let same = all.chunk_by(|a, b| a == b);
        same.map(|same| (same[0], same.len())).collect()
    }

    /// Whether the triangles that stay still look to the same side as those of the mesh.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place that leaves.
    /// * `kept` - The one that it becomes.
    fn keeps_its_sides(&self, gone: u32, kept: u32) -> bool {
        self.around[gone as usize].iter().all(|index| {
            let corners = self.corners(*index);
            let after = corners.map(|corner| if corner == gone { kept } else { corner });
            let after = normal(after.map(|corner| self.position(corner)));
            let before = self.triangles[*index as usize].normal;
            corners.contains(&kept) || after.dot(before) > LARGEST_TURN
        })
    }

    /// How far what is at a place goes once it becomes another one: the surface, its texture and its shading. The
    /// edges around it count too, since the surface can fold along others. Each side of a cut is apart.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place that leaves.
    /// * `kept` - The one that it becomes.
    /// * `moves` - The vertex that each of its vertices becomes.
    /// * `most` - Over this, how large the change is does not matter.
    fn change(&self, gone: u32, kept: u32, moves: &[[u32; 2]], most: f32) -> f32 {
        let length = self.position(gone).distance(self.position(kept));
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut largest: f32 = 0.0;
        for [from, to] in moves {
            self.cut(kept, [*from, *to], &mut before, &mut after);
            if after.is_empty() {
                return length;
            }
            let texture = length_of_texture(&before);
            let gone = [self.vertices[*from as usize]].into_iter();
            for point in gone.chain(before.iter().map(Triangle::middle_of_side)) {
                let Some((distance, there)) = closest(point.position.into(), &after) else {
                    return length;
                };
                let slide = (Vec2::from(point.uv) - Vec2::from(there.uv)) * texture;
                let turn = Vec3::from(point.normal).distance(there.normal.into());
                let tint = tint(point.color, there.color);
                let look = (turn * SHADING).max(tint * COLORING) * length;
                let change = distance.max(slide.length()).max(look);
                largest = largest.max(change);
                if largest >= most {
                    return largest;
                }
            }
        }
        largest
    }

    /// The triangles around a vertex, before and after it becomes another one.
    ///
    /// # Arguments
    ///
    /// * `kept` - The place of the other one.
    /// * `vertices` - The vertex, then the other one.
    /// * `before` - Gets the triangles of now. Each one starts with the vertex.
    /// * `after` - Gets those that are left.
    fn cut(
        &self,
        kept: u32,
        vertices: [u32; 2],
        before: &mut Vec<Triangle>,
        after: &mut Vec<Triangle>,
    ) {
        before.clear();
        after.clear();
        let [from, to] = vertices.map(|vertex| self.vertices[vertex as usize]);
        for index in &self.around[self.place_of[vertices[0] as usize] as usize] {
            let mut corners = self.triangles[*index as usize].vertices;
            let Some(first) = corners.iter().position(|it| *it == vertices[0]) else {
                continue;
            };
            corners.rotate_left(first);
            let [_, b, c] = corners.map(|corner| self.vertices[corner as usize]);
            before.push(Triangle([from, b, c]));
            if self.vertex_at(*index, kept).is_none() {
                after.push(Triangle([to, b, c]));
            }
        }
    }

    /// Replaces a place by another one, and looks again at what is around.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place that leaves.
    /// * `best` - What it becomes.
    fn remove(&mut self, gone: u32, best: &Move) {
        let kept = best.kept;
        for index in std::mem::take(&mut self.around[gone as usize]) {
            let corners = self.corners(index);
            let triangle = &mut self.triangles[index as usize];
            triangle.error = best.error;
            if !corners.contains(&kept) {
                triangle.vertices = triangle.vertices.map(|vertex| {
                    let new = best.vertices.iter().find(|[from, _]| *from == vertex);
                    new.map_or(vertex, |[_, to]| *to)
                });
                self.around[kept as usize].push(index);
                continue;
            }
            triangle.is_alive = false;
            self.alive -= 1;
            for corner in corners {
                self.around[corner as usize].retain(|it| *it != index);
            }
        }
        self.add_candidate(kept);
        for (other, _) in self.neighbors(kept) {
            self.add_candidate(other);
        }
    }
}

/// Where a triangle looks, with a length of 1. Zero if it has no surface.
///
/// # Arguments
///
/// * `corners` - The triangle.
fn normal(corners: [Vec3; 3]) -> Vec3 {
    let [a, b, c] = corners.map(|corner| corner.as_dvec3());
    (b - a).cross(c - a).normalize_or_zero().as_vec3()
}

/// How long a texture that has a size of 1 is on some triangles, along each of its axes. Zero along one that does not
/// change on them.
///
/// # Arguments
///
/// * `triangles` - The triangles.
fn length_of_texture(triangles: &[Triangle]) -> Vec2 {
    let (mut length, mut size) = (0.0, Vec2::ZERO);
    for Triangle([a, b, c]) in triangles {
        for [a, b] in [[a, b], [b, c], [c, a]] {
            length += Vec3::from(a.position).distance(b.position.into());
            size += (Vec2::from(a.uv) - Vec2::from(b.uv)).abs();
        }
    }
    size.to_array()
        .map(|size| if size > 0.0 { length / size } else { 0.0 })
        .into()
}

/// How different two colors are on a screen, from 0 to 1.
///
/// # Arguments
///
/// * `one` - The first color.
/// * `other` - The other one.
fn tint(one: [u8; 4], other: [u8; 4]) -> f32 {
    let differences = one.iter().zip(other).map(|(a, b)| a.abs_diff(b));
    f32::from(differences.max().unwrap_or_default()) / 255.0
}

/// For each item, the first one that is the same.
///
/// # Arguments
///
/// * `items` - The items.
fn first_of_each<T: Eq + Hash>(items: impl Iterator<Item = T>) -> Vec<u32> {
    let mut known = HashMap::new();
    let first = (0..).zip(items);
    first
        .map(|(index, item)| *known.entry(item).or_insert(index))
        .collect()
}

/// A position that can be compared. Both zeros are the same.
///
/// # Arguments
///
/// * `position` - The position.
fn position_bits(position: [f32; 3]) -> [u32; 3] {
    position.map(|value| (value + 0.0).to_bits())
}

/// The bytes of a vertex, that can be compared. Both zeros are the same.
///
/// # Arguments
///
/// * `vertex` - The vertex.
fn vertex_bytes(vertex: Vertex) -> [u8; size_of::<Vertex>()] {
    let vertex = Vertex {
        position: vertex.position.map(|value| value + 0.0),
        normal: vertex.normal.map(|value| value + 0.0),
        uv: vertex.uv.map(|value| value + 0.0),
        color: vertex.color,
    };
    let mut bytes = [0; size_of::<Vertex>()];
    bytes.copy_from_slice(bytes_of(&vertex));
    bytes
}
