use bytemuck::bytes_of;
use glam::{DVec3, Vec3};
use scene_types::{Mesh, Quadric, Vertex};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::hash::Hash;

/// How much an edge that has to stay in place counts, next to the surface around it.
const BORDER: f64 = 10.0;
/// The lowest cosine between a triangle before and after a change.
const LARGEST_TURN: f64 = 0.3;
/// How far a surface goes at most, next to the average distance that the planes give.
const FURTHEST: f64 = 2.0;

/// The triangles of a mesh while vertices are removed.
///
/// Vertices never move and none is added, so every version of the mesh can use the same ones. A
/// place can have several vertices, where the normal or the texture is cut. All of those leave
/// together, each one for a vertex that is on its side of the cut.
pub struct Surface {
    /// The place of each vertex.
    place_of: Vec<u32>,
    places: Vec<Place>,
    /// Vertices.
    triangles: Vec<[u32; 3]>,
    is_alive: Vec<bool>,
    alive: usize,
    /// Each place at most once.
    candidates: BinaryHeap<Candidate>,
    /// The largest one until now, as a square.
    error: f64,
}

struct Place {
    position: DVec3,
    /// The planes that were around it, and around those that became it.
    planes: Quadric,
    /// The sum of the weights of the planes.
    weight: f64,
    /// The triangles that use it.
    around: Vec<u32>,
    /// Whether it is among the candidates.
    is_candidate: bool,
}

/// A place that could become one of its neighbors.
#[derive(Clone, Copy, PartialEq)]
struct Candidate {
    /// How far the surface would go, as a square. The last time that it was measured.
    error: f64,
    gone: u32,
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
        let errors = other.error.total_cmp(&self.error);
        errors.then_with(|| other.gone.cmp(&self.gone))
    }
}

impl Surface {
    /// Finds which vertices are at the same place, and the planes around each place.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &Mesh) -> Self {
        let vertices = mesh.vertices();
        let same = first_of_each(vertices.iter().map(|vertex| without_sign_of_zero(*vertex)));
        let place_of = first_of_each(vertices.iter().map(|it| position_bits(it.position)));
        let position = |vertex: &Vertex| Vec3::from(vertex.position).as_dvec3();
        let places = vertices.iter().map(|vertex| Place {
            position: position(vertex),
            planes: Quadric::default(),
            weight: 0.0,
            around: Vec::new(),
            is_candidate: false,
        });
        let triangles = mesh.indices().chunks_exact(3);
        let triangles = triangles.map(|it| [it[0], it[1], it[2]].map(|index| same[index as usize]));
        let is_whole = |triangle: &[u32; 3]| {
            let [a, b, c] = triangle.map(|vertex| place_of[vertex as usize]);
            a != b && b != c && c != a
        };
        let triangles: Vec<_> = triangles.filter(is_whole).collect();
        let mut surface = Self {
            places: places.collect(),
            place_of,
            is_alive: vec![true; triangles.len()],
            alive: triangles.len(),
            triangles,
            candidates: BinaryHeap::new(),
            error: 0.0,
        };
        surface.measure();
        for place in 0..surface.places.len() as u32 {
            surface.add_candidate(place);
        }
        surface
    }

    /// How many triangles are left.
    pub fn count(&self) -> usize {
        self.alive
    }

    /// How far the surface went from the mesh, more or less.
    pub fn error(&self) -> f32 {
        (self.error.sqrt() * FURTHEST) as f32
    }

    /// The triangles that are left, as vertices of the mesh.
    pub fn indices(&self) -> Vec<u32> {
        let alive = self.triangles.iter().zip(&self.is_alive);
        let alive = alive.filter(|(_, is_alive)| **is_alive);
        alive.flat_map(|(triangle, _)| *triangle).collect()
    }

    /// Removes vertices one by one, those that change the surface the least first.
    ///
    /// The errors of the candidates are only measured again once they come first, because most of what is around
    /// a place changes several times before.
    ///
    /// # Arguments
    ///
    /// * `wanted` - How many triangles to leave. There can be more if the surface would break.
    pub fn reduce(&mut self, wanted: usize) {
        while self.alive > wanted {
            let Some(first) = self.candidates.pop() else {
                return;
            };
            self.place_mut(first.gone).is_candidate = false;
            let Some((best, kept, moves)) = self.best_move(first.gone) else {
                continue;
            };
            if self.candidates.peek().is_some_and(|next| *next > best) {
                self.place_mut(best.gone).is_candidate = true;
                self.candidates.push(best);
                continue;
            }
            self.error = self.error.max(best.error);
            self.remove(best.gone, kept, &moves);
        }
    }

    /// The neighbor that a place can become with the smallest change, and which vertex each one of it becomes.
    /// `None` if it has to stay.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place.
    fn best_move(&self, gone: u32) -> Option<(Candidate, u32, Vec<[u32; 2]>)> {
        let neighbors = self.neighbors(gone).into_iter();
        let errors = neighbors.map(|(kept, _)| (self.error_of(gone, kept), kept));
        let mut errors: Vec<_> = errors.collect();
        errors.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        errors.into_iter().find_map(|(error, kept)| {
            let moves = self.moves(gone, kept)?;
            Some((Candidate { error, gone }, kept, moves))
        })
    }

    /// What is known about a place.
    ///
    /// # Arguments
    ///
    /// * `place` - Its number.
    fn place(&self, place: u32) -> &Place {
        &self.places[place as usize]
    }

    /// The same, to change it.
    ///
    /// # Arguments
    ///
    /// * `place` - Its number.
    fn place_mut(&mut self, place: u32) -> &mut Place {
        &mut self.places[place as usize]
    }

    /// The places of the corners of a triangle.
    ///
    /// # Arguments
    ///
    /// * `index` - The triangle.
    fn corners(&self, index: u32) -> [u32; 3] {
        self.triangles[index as usize].map(|vertex| self.place_of[vertex as usize])
    }

    /// Finds the triangles and the planes around each place. The edges that something else than
    /// their two triangles can see have a wall, for them to stay in place.
    fn measure(&mut self) {
        let mut sides: HashMap<[u32; 2], [u32; 2]> = HashMap::new();
        for (index, triangle) in (0..).zip(&self.triangles) {
            for [a, b] in edges(*triangle) {
                let ends = [a, b].map(|vertex| self.place_of[vertex as usize]);
                sides.insert(ends, [a, b]);
            }
            for corner in self.corners(index) {
                self.places[corner as usize].around.push(index);
            }
        }
        for index in 0..self.triangles.len() as u32 {
            let corners = self.corners(index);
            let [a, b, c] = corners.map(|corner| self.place(corner).position);
            let area = (b - a).cross(c - a);
            let normal = area.normalize_or_zero();
            self.add_plane(
                &corners,
                Quadric::plane(normal, a, area.length()),
                area.length(),
            );
            for [a, b] in edges(self.triangles[index as usize]) {
                let ends = [a, b].map(|vertex| self.place_of[vertex as usize]);
                if sides.get(&[ends[1], ends[0]]) == Some(&[b, a]) {
                    continue;
                }
                let [from, to] = ends.map(|end| self.place(end).position);
                let across = (to - from).cross(normal).normalize_or_zero();
                let weight = from.distance_squared(to) * BORDER;
                self.add_plane(&ends, Quadric::plane(across, from, weight), weight);
            }
        }
    }

    /// Adds a plane that some places have to stay close to.
    ///
    /// # Arguments
    ///
    /// * `places` - The places.
    /// * `plane` - The plane.
    /// * `weight` - How much it counts.
    fn add_plane(&mut self, places: &[u32], plane: Quadric, weight: f64) {
        for place in places {
            let place = self.place_mut(*place);
            place.planes += plane;
            place.weight += weight;
        }
    }

    /// Adds a place to the candidates, if it is not there yet and has neighbors.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place.
    fn add_candidate(&mut self, gone: u32) {
        if self.place(gone).is_candidate {
            return;
        }
        let around = self.place(gone).around.iter();
        let neighbors = around.flat_map(|index| self.corners(*index));
        let neighbors = neighbors.filter(|corner| *corner != gone);
        let errors = neighbors.map(|kept| self.error_of(gone, kept));
        if let Some(error) = errors.min_by(f64::total_cmp) {
            self.place_mut(gone).is_candidate = true;
            self.candidates.push(Candidate { error, gone });
        }
    }

    /// How far the surface goes if a place becomes another one, as a square.
    ///
    /// # Arguments
    ///
    /// * `gone` - The one that leaves.
    /// * `kept` - The one that stays.
    fn error_of(&self, gone: u32, kept: u32) -> f64 {
        let [gone, kept] = [gone, kept].map(|it| self.place(it));
        let planes = gone.planes + kept.planes;
        let weight = gone.weight + kept.weight;
        planes.error(kept.position) / weight.max(f64::MIN_POSITIVE)
    }

    /// Which vertex each one of a place becomes. `None` if the surface or its texture would break.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place that leaves.
    /// * `kept` - The one that it becomes.
    fn moves(&self, gone: u32, kept: u32) -> Option<Vec<[u32; 2]>> {
        let around = &self.place(gone).around;
        let shared = around
            .iter()
            .filter(|it| self.corners(**it).contains(&kept));
        let count = shared.clone().count();
        let mut moves: Vec<[u32; 2]> = Vec::with_capacity(count);
        for index in shared {
            let vertex = |place| self.vertex_at(*index, place);
            let (from, to) = (vertex(gone)?, vertex(kept)?);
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
        let is_right = around.iter().all(has_move)
            && self.stays_a_surface(gone, kept, count)
            && self.keeps_its_sides(gone, kept);
        is_right.then_some(moves)
    }

    /// The vertex that a triangle has at a place.
    ///
    /// # Arguments
    ///
    /// * `index` - The triangle.
    /// * `place` - The place.
    fn vertex_at(&self, index: u32, place: u32) -> Option<u32> {
        let mut vertices = self.triangles[index as usize].into_iter();
        vertices.find(|vertex| self.place_of[*vertex as usize] == place)
    }

    /// Whether no part gets glued to another one, or closes a hole.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place that leaves.
    /// * `kept` - The one that it becomes.
    /// * `shared` - How many triangles have both.
    fn stays_a_surface(&self, gone: u32, kept: u32, shared: usize) -> bool {
        let [mut others, neighbors] = [gone, kept].map(|place| self.neighbors(place));
        let is_open = others.iter().any(|(_, count)| *count == 1);
        let is_simple = others.iter().all(|(_, count)| *count <= 2);
        others.retain(|(place, _)| neighbors.iter().any(|(other, _)| other == place));
        is_simple && others.len() == shared && (!is_open || shared == 1)
    }

    /// The places around another one, with how many triangles have both.
    ///
    /// # Arguments
    ///
    /// * `place` - The one in the middle.
    fn neighbors(&self, place: u32) -> Vec<(u32, usize)> {
        let around = self.place(place).around.iter();
        let corners = around.flat_map(|index| self.corners(*index));
        let mut all: Vec<_> = corners.filter(|corner| *corner != place).collect();
        all.sort_unstable();
        let same = all.chunk_by(|a, b| a == b);
        same.map(|same| (same[0], same.len())).collect()
    }

    /// Whether the triangles that stay still look to the same side.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place that leaves.
    /// * `kept` - The one that it becomes.
    fn keeps_its_sides(&self, gone: u32, kept: u32) -> bool {
        self.place(gone).around.iter().all(|index| {
            let corners = self.corners(*index);
            let after = corners.map(|corner| if corner == gone { kept } else { corner });
            let [before, after] = [corners, after].map(|corners| {
                let [a, b, c] = corners.map(|corner| self.place(corner).position);
                (b - a).cross(c - a)
            });
            corners.contains(&kept)
                || before.dot(after) > LARGEST_TURN * before.length() * after.length()
        })
    }

    /// Replaces a place by another one, and looks again at what is around.
    ///
    /// # Arguments
    ///
    /// * `gone` - The place that leaves.
    /// * `kept` - The one that it becomes.
    /// * `moves` - Which vertex each one of it becomes.
    fn remove(&mut self, gone: u32, kept: u32, moves: &[[u32; 2]]) {
        let around = std::mem::take(&mut self.place_mut(gone).around);
        for index in around {
            if self.corners(index).contains(&kept) {
                self.is_alive[index as usize] = false;
                self.alive -= 1;
                for corner in self.corners(index) {
                    self.place_mut(corner).around.retain(|it| *it != index);
                }
                continue;
            }
            for vertex in &mut self.triangles[index as usize] {
                let new = moves.iter().find(|[from, _]| from == vertex);
                *vertex = new.map_or(*vertex, |[_, to]| *to);
            }
            self.place_mut(kept).around.push(index);
        }
        let Place { planes, weight, .. } = self.places[gone as usize];
        self.add_plane(&[kept], planes, weight);
        self.add_candidate(kept);
        for (other, _) in self.neighbors(kept) {
            self.add_candidate(other);
        }
    }
}

/// The sides of a triangle, each one with its ends in the order of the triangle.
///
/// # Arguments
///
/// * `corners` - The corners.
fn edges(corners: [u32; 3]) -> [[u32; 2]; 3] {
    let [a, b, c] = corners;
    [[a, b], [b, c], [c, a]]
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
fn without_sign_of_zero(vertex: Vertex) -> [u8; size_of::<Vertex>()] {
    let vertex = Vertex {
        position: vertex.position.map(|value| value + 0.0),
        normal: vertex.normal.map(|value| value + 0.0),
        uv: vertex.uv.map(|value| value + 0.0),
    };
    let mut bytes = [0; size_of::<Vertex>()];
    bytes.copy_from_slice(bytes_of(&vertex));
    bytes
}
