use crate::web::{Webs, each};
use edit_mesh_types::{Domain, names};
use glam::DVec3;
use mesh_tools_types::in_parallel;
use sculpt_types::{SculptEdit, SculptInput};
use std::collections::HashMap;

/// The most times that the surface gets closer to the fair one. Only very large groups need more.
const MOST_ROUNDS: usize = 1500;

/// What is left to do once the surface is fair, as a part of what there was at the start.
const DONE: f64 = 1e-10;

/// What a fair surface keeps around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeps {
    /// Where its border is, as a soap film.
    Places,
    /// The same, and where the surface goes there, for no crease to be seen.
    Slopes,
}

/// The vertices inside a group, with what they are linked to: first those that can move, then those beside them, then
/// those that are beside these.
struct Patch {
    vertices: Vec<u32>,
    free: usize,
    /// The places in the list of the neighbors of the vertices that can move, and of those beside them.
    near: Vec<Vec<usize>>,
    /// How much the bend at each of these counts.
    weights: Vec<f64>,
}

/// Makes a group as smooth as its border allows. What is protected moves less.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `group` - The group.
/// * `keeps` - What stays at its border.
///
/// # Errors
///
/// Fails if no vertex can move.
pub fn fair(input: &SculptInput, group: i32, keeps: Keeps) -> Result<SculptEdit, &'static str> {
    let patch = Patch::new(input, group).ok_or("Nothing inside this group can move")?;
    let start = patch.vertices.iter();
    let start = start.map(|vertex| input.mesh.position(*vertex).as_dvec3());
    let fair = patch.solve(start.collect(), keeps);
    let mut places = input.mesh.positions().to_vec();
    for (vertex, new) in patch.vertices[..patch.free].iter().zip(fair) {
        let vertex = *vertex as usize;
        let free = 1.0 - input.mask[vertex];
        places[vertex] = places[vertex].lerp(new.as_vec3(), free);
    }
    Ok(SculptEdit::Places(places))
}

impl Patch {
    /// The vertices whose faces are all in a group, and that something around holds. `None` if there are none.
    ///
    /// # Arguments
    ///
    /// * `input` - The sculpture.
    /// * `group` - The group.
    fn new(input: &SculptInput, group: i32) -> Option<Self> {
        let free = held_inside(input, group);
        let mut patch = Self {
            free: free.len(),
            near: Vec::new(),
            weights: Vec::new(),
            vertices: free,
        };
        let known = (0..).zip(&patch.vertices);
        let mut known: HashMap<_, _> = known.map(|(index, vertex)| (*vertex, index)).collect();
        let mut index = 0;
        let mut beside = patch.free;
        while index < beside {
            let vertex = patch.vertices[index];
            let near = input.neighbors(vertex).map(|next| {
                *known.entry(next).or_insert_with(|| {
                    patch.vertices.push(next);
                    patch.vertices.len() - 1
                })
            });
            let near: Vec<_> = near.collect();
            patch.weights.push(match is_on_border(input, vertex) {
                true => 0.0,
                false => (near.len() as f64).powi(-2),
            });
            patch.near.push(near);
            index += 1;
            if index == patch.free {
                beside = patch.vertices.len();
            }
        }
        (patch.free > 0).then_some(patch)
    }

    /// Where the vertices that can move are on the fair surface, with the method of conjugate gradients.
    ///
    /// # Arguments
    ///
    /// * `places` - Where all of them are now.
    /// * `keeps` - What stays at the border.
    fn solve(&self, mut places: Vec<DVec3>, keeps: Keeps) -> Vec<DVec3> {
        let webs = Webs::new(&self.near[..self.free]);
        let mut left: Vec<_> = self.pull(&places, keeps).iter().map(|it| -*it).collect();
        let mut guess = self.guess(&webs, &left, keeps);
        let mut way = vec![DVec3::ZERO; places.len()];
        way[..self.free].copy_from_slice(&guess);
        let mut size = product(&left, &guess);
        let enough = size * DONE;
        for _ in 0..MOST_ROUNDS {
            if size.cmple(enough).all() {
                break;
            }
            let pull = self.pull(&way, keeps);
            let step = divided(size, product(&way[..self.free], &pull));
            for (index, pull) in pull.iter().enumerate() {
                places[index] += way[index] * step;
                left[index] -= *pull * step;
            }
            guess = self.guess(&webs, &left, keeps);
            let new = product(&left, &guess);
            let kept = divided(new, size);
            for (way, guess) in way.iter_mut().zip(&guess) {
                *way = *guess + *way * kept;
            }
            size = new;
        }
        places.truncate(self.free);
        places
    }

    /// About how far each vertex has to go for what is left to pull it. The better this is, the fewer rounds there are.
    ///
    /// # Arguments
    ///
    /// * `webs` - The vertices as points held by springs.
    /// * `left` - How hard each one is still pulled.
    /// * `keeps` - What stays at the border.
    fn guess(&self, webs: &Webs, left: &[DVec3], keeps: Keeps) -> Vec<DVec3> {
        let once = webs.rest(left);
        if keeps == Keeps::Places {
            return once;
        }
        let bends = each(self.free, |index| once[index] / self.weights[index]);
        webs.rest(&bends)
    }

    /// How hard each vertex that can move is pulled away from the fair surface.
    ///
    /// # Arguments
    ///
    /// * `places` - Where all of them are.
    /// * `keeps` - What stays at the border.
    fn pull(&self, places: &[DVec3], keeps: Keeps) -> Vec<DVec3> {
        match keeps {
            Keeps::Places => each(self.free, |index| self.bend(places, index)),
            Keeps::Slopes => {
                let bends = each(self.near.len(), |index| {
                    self.bend(places, index) * self.weights[index]
                });
                each(self.free, |index| self.bend(&bends, index))
            }
        }
    }

    /// How far a vertex is from the middle of its neighbors, as many times as there are neighbors.
    ///
    /// # Arguments
    ///
    /// * `places` - Where all of them are.
    /// * `index` - The place of the vertex in the list.
    fn bend(&self, places: &[DVec3], index: usize) -> DVec3 {
        let near = self.near[index].iter();
        near.map(|next| places[index] - places[*next]).sum()
    }
}

/// The vertices whose faces are all in a group, if something around holds them. Those of the border of the mesh do not
/// move, nor those of a group without a border, that would all go to one point.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `group` - The group.
fn held_inside(input: &SculptInput, group: i32) -> Vec<u32> {
    let hidden = input.mesh.values::<bool>(Domain::Vertex, names::HIDDEN);
    let mut is_inside = in_parallel(input.mask.len(), |vertex| {
        let mut faces = input.topology.vertex_faces(vertex as u32).peekable();
        faces.peek().is_some()
            && faces
                .all(|face| input.groups[face as usize] == group && !input.hidden[face as usize])
            && hidden.is_none_or(|hidden| !hidden[vertex])
            && !is_on_border(input, vertex as u32)
    });
    let outside = (0..).zip(&is_inside).filter(|(_, is_inside)| !**is_inside);
    let mut waiting: Vec<u32> = outside.map(|(vertex, _)| vertex).collect();
    let mut held = Vec::new();
    while let Some(vertex) = waiting.pop() {
        for next in input.neighbors(vertex) {
            if std::mem::take(&mut is_inside[next as usize]) {
                held.push(next);
                waiting.push(next);
            }
        }
    }
    held.sort_unstable();
    held
}

/// Whether a vertex is on the border of the mesh.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `vertex` - The vertex.
fn is_on_border(input: &SculptInput, vertex: u32) -> bool {
    let mut edges = input.topology.vertex_edges(vertex).iter();
    edges.any(|edge| input.topology.edge_faces(*edge).count() == 1)
}

/// The sum of the products of two lists, along each axis.
///
/// # Arguments
///
/// * `a` - A list.
/// * `b` - The other one.
fn product(a: &[DVec3], b: &[DVec3]) -> DVec3 {
    a.iter().zip(b).map(|(a, b)| *a * *b).sum()
}

/// A division along each axis. 0 where it has no result, as nothing is left to do there.
///
/// # Arguments
///
/// * `a` - What is divided.
/// * `b` - What divides it.
fn divided(a: DVec3, b: DVec3) -> DVec3 {
    DVec3::select(b.cmpgt(DVec3::ZERO), a / b, DVec3::ZERO)
}
