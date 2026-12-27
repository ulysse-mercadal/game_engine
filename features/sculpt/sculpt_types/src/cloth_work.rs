use crate::cloth::ClothFeel;
use crate::cloth_links::{Link, links_of};
use crate::surface::compute;
use edit_mesh_types::{EditMesh, Topology};
use glam::{Mat3, Vec3};
use mesh_tools_types::random_bumps;
use std::ops::Range;

/// How many times longer or shorter cloth gets at most, however long the brush stays at the same place.
const LONGEST: f32 = 4.0;

/// How many times the links get their length back each time that the cloth moves.
const ROUNDS: usize = 12;

/// How far a vertex goes toward what its links ask for each round. Above 1, the links agree in fewer rounds.
const EAGERNESS: f32 = 1.5;

/// How large the first folds are, in edges.
const FOLD: f32 = 4.0;

/// How far the first motion goes, in edges. Nobody sees it on cloth that has no reason to fold.
const NUDGE: f32 = 0.004;

/// What moves a vertex of the cloth.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ClothPull {
    /// Gives it this speed.
    Push(Vec3),
    /// Brings it to this place, more or less strongly, from 0 to 1.
    Hold(Vec3, f32),
    /// Makes its links longer by this part of their length.
    Grow(f32),
}

/// What holds cloth together. Each list with no other unit has a value for each vertex of the mesh.
pub(crate) struct ClothWeb {
    /// Where the vertices are when nothing pulls them.
    start: Vec<Vec3>,
    /// How much each of them can move, from 0 to 1.
    free: Vec<f32>,
    /// Those that can.
    moving: Vec<u32>,
    /// Those that could before the last [`hold_all`](Self::hold_all).
    could_move: Vec<bool>,
    /// Which [links](Self::links) each of them has. `None` for one that could never move.
    links_of: Vec<Option<Range<usize>>>,
    links: Vec<Link>,
}

/// Cloth at some time. Each list has a value for each vertex of the mesh.
#[derive(Clone)]
pub(crate) struct ClothShape {
    pub places: Vec<Vec3>,
    /// Where the vertices were the time before.
    before: Vec<Vec3>,
    /// How many times longer the links of each of them became.
    growth: Vec<f32>,
}

/// How cloth moves once.
pub(crate) struct ClothStep<'a> {
    pub feel: &'a ClothFeel,
    /// What moves some of its vertices.
    pub pulls: &'a [(u32, ClothPull)],
    /// Keeps the directions that a vertex can go along.
    pub axes: Mat3,
    /// The farthest that a vertex goes by itself.
    pub farthest: f32,
}

impl ClothWeb {
    /// Cloth that cannot move yet.
    ///
    /// # Arguments
    ///
    /// * `places` - Where its vertices are.
    pub fn new(places: &[Vec3]) -> Self {
        Self {
            start: places.to_vec(),
            free: vec![0.0; places.len()],
            moving: Vec::new(),
            could_move: vec![false; places.len()],
            links_of: vec![None; places.len()],
            links: Vec::new(),
        }
    }

    /// The vertices that can move.
    pub fn moving(&self) -> &[u32] {
        &self.moving
    }

    /// Whether a vertex can move.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn is_free(&self, vertex: u32) -> bool {
        self.free[vertex as usize] > 0.0
    }

    /// Keeps all the vertices where they are, until they are [loosened](Self::loosen) again.
    pub fn hold_all(&mut self) {
        self.could_move.fill(false);
        for vertex in self.moving.drain(..) {
            self.free[vertex as usize] = 0.0;
            self.could_move[vertex as usize] = true;
        }
    }

    /// Lets vertices move, at least this much. Returns those that did not move until now.
    ///
    /// # Arguments
    ///
    /// * `free` - The vertices, with how much they can move, from 0 to 1.
    pub fn loosen(&mut self, free: &[(u32, f32)]) -> Vec<u32> {
        let mut new = Vec::new();
        for (vertex, free) in free.iter().filter(|(_, free)| *free > 0.0) {
            let index = *vertex as usize;
            if self.free[index] == 0.0 {
                self.moving.push(*vertex);
                new.extend((!self.could_move[index]).then_some(*vertex));
            }
            self.free[index] = self.free[index].max(*free);
        }
        new
    }

    /// Finds the links of the vertices that never had some.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - What is around each element of it.
    /// * `vertices` - The vertices, each one once.
    pub fn link(&mut self, mesh: &EditMesh, topology: &Topology, vertices: &[u32]) {
        let is_alone = |vertex: &&u32| self.links_of[**vertex as usize].is_none();
        let alone: Vec<_> = vertices.iter().filter(is_alone).copied().collect();
        let links = compute(&alone, |vertex| {
            links_of(mesh, topology, &self.start, vertex)
        });
        for (vertex, links) in alone.into_iter().zip(links) {
            let first = self.links.len();
            self.links.extend(links);
            self.links_of[vertex as usize] = Some(first..self.links.len());
        }
    }

    /// The links of a vertex. None if it could never move.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn links(&self, vertex: u32) -> &[Link] {
        let range = self.links_of[vertex as usize].clone();
        &self.links[range.unwrap_or_default()]
    }

    /// Lets the cloth move once.
    ///
    /// # Arguments
    ///
    /// * `shape` - The cloth. Its vertices that cannot move stay where they are.
    /// * `step` - How it moves.
    pub fn step(&self, shape: &mut ClothShape, step: &ClothStep) {
        let pulls = step.pulls.iter();
        let pulls = pulls.filter(|(vertex, pull)| self.is_free(*vertex) && pull.is_finite());
        let pulls: Vec<_> = pulls.copied().collect();
        let moving = self.moving.iter();
        let from: Vec<_> = moving.map(|it| shape.places[*it as usize]).collect();
        self.go_on(shape, step, &pulls);
        self.come_together(shape, &pulls);
        for (vertex, from) in self.moving.iter().zip(from) {
            let index = *vertex as usize;
            let place = from + step.axes * (shape.places[index] - from);
            shape.places[index] = if place.is_finite() { place } else { from };
        }
    }

    /// Moves each vertex as if nothing held it to the others: with the speed that it has and the one that it gets.
    ///
    /// # Arguments
    ///
    /// * `shape` - The cloth.
    /// * `step` - How it moves.
    /// * `pulls` - What moves the vertices that can.
    fn go_on(&self, shape: &mut ClothShape, step: &ClothStep, pulls: &[(u32, ClothPull)]) {
        for vertex in &self.moving {
            let index = *vertex as usize;
            let place = shape.places[index];
            let speed = (place - shape.before[index]) * (1.0 - step.feel.damping);
            shape.before[index] = place;
            shape.places[index] += speed * self.free[index];
        }
        for (vertex, pull) in pulls {
            let index = *vertex as usize;
            let free = self.free[index];
            match pull {
                ClothPull::Push(speed) => shape.places[index] += speed / step.feel.mass * free,
                ClothPull::Grow(by) => {
                    let growth = shape.growth[index] * (1.0 + by * free);
                    shape.growth[index] = growth.clamp(LONGEST.recip(), LONGEST);
                }
                ClothPull::Hold(..) => {}
            }
        }
        for vertex in &self.moving {
            let index = *vertex as usize;
            let before = shape.before[index];
            let motion = (shape.places[index] - before).clamp_length_max(step.farthest);
            let share = step.feel.memory * self.free[index];
            shape.places[index] = (before + motion).lerp(self.start[index], share);
        }
    }

    /// Brings the vertices back to the distance that they have to be from each other.
    ///
    /// # Arguments
    ///
    /// * `shape` - The cloth.
    /// * `pulls` - What moves the vertices that can.
    fn come_together(&self, shape: &mut ClothShape, pulls: &[(u32, ClothPull)]) {
        for _ in 0..ROUNDS {
            let places = compute(&self.moving, |vertex| self.pulled_back(shape, vertex));
            for (vertex, place) in self.moving.iter().zip(places) {
                shape.places[*vertex as usize] = place;
            }
            hold(shape, pulls);
        }
    }

    /// Where the links of a vertex bring it. All of them count before any vertex moves, for their order not to: cloth that is
    /// the same on two sides stays so.
    ///
    /// # Arguments
    ///
    /// * `shape` - The cloth.
    /// * `vertex` - The vertex.
    fn pulled_back(&self, shape: &ClothShape, vertex: u32) -> Vec3 {
        let index = vertex as usize;
        let (place, free, growth) = (shape.places[index], self.free[index], shape.growth[index]);
        let mut asked = Vec3::ZERO;
        let mut total = 0.0;
        for link in self.links(vertex) {
            let other = link.to as usize;
            let way = shape.places[other] - place;
            let now = way.length();
            if now <= f32::MIN_POSITIVE {
                continue;
            }
            let length = link.length * (growth + shape.growth[other]) / 2.0;
            let share = free / (free + self.free[other]);
            asked += way * ((now - length) / now * share * link.strength);
            total += link.strength;
        }
        match total > 0.0 {
            true => place + asked * (EAGERNESS / total),
            false => place,
        }
    }

    /// Gives almost no speed to a vertex that starts to move, which lets flat cloth fold.
    ///
    /// # Arguments
    ///
    /// * `shape` - The cloth.
    /// * `vertex` - The vertex.
    /// * `normal` - Where the surface looks there, with a length of 1.
    /// * `twins` - Where the vertex is for each side of the symmetry, for the folds to be the same on all of them.
    pub fn stir(&self, shape: &mut ClothShape, vertex: u32, normal: Vec3, twins: &[Vec3]) {
        let index = vertex as usize;
        shape.before[index] = shape.places[index];
        let lengths = self.links(vertex).iter().map(|link| link.length);
        let edge = lengths.fold(f32::INFINITY, f32::min);
        if edge > 0.0 && edge.is_finite() {
            let bumps = twins
                .iter()
                .map(|twin| random_bumps(*twin / (edge * FOLD)) - 0.5);
            let push = bumps.sum::<f32>() / twins.len() as f32;
            shape.before[index] -= normal * (push * edge * NUDGE);
        }
    }
}

impl ClothPull {
    /// Whether it goes somewhere.
    fn is_finite(&self) -> bool {
        match self {
            Self::Push(way) => way.is_finite(),
            Self::Hold(place, strength) => place.is_finite() && strength.is_finite(),
            Self::Grow(by) => by.is_finite(),
        }
    }
}

impl ClothShape {
    /// Cloth that has no speed.
    ///
    /// # Arguments
    ///
    /// * `places` - Where its vertices are.
    pub fn new(places: &[Vec3]) -> Self {
        Self {
            places: places.to_vec(),
            before: places.to_vec(),
            growth: vec![1.0; places.len()],
        }
    }

    /// Puts a vertex somewhere else without changing its speed.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `place` - Its new place.
    pub fn put(&mut self, vertex: u32, place: Vec3) {
        let index = vertex as usize;
        self.before[index] += place - self.places[index];
        self.places[index] = place;
    }
}

/// Brings the vertices that something holds closer to their place.
///
/// # Arguments
///
/// * `shape` - The cloth.
/// * `pulls` - What moves its vertices.
fn hold(shape: &mut ClothShape, pulls: &[(u32, ClothPull)]) {
    for (vertex, pull) in pulls {
        if let ClothPull::Hold(goal, strength) = pull {
            let place = &mut shape.places[*vertex as usize];
            *place = place.lerp(*goal, *strength);
        }
    }
}
