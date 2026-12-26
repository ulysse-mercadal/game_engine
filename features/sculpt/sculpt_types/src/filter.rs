use crate::around::{middle_along_groups, middle_around};
use edit_mesh_types::{Domain, EditMesh, Topology, newell_normal};
use glam::{Mat3, Vec3};
use mesh_tools_types::in_parallel;
use std::sync::{Arc, OnceLock};

/// How many passes an amount of 1 is, for a filter that is done again and again.
const PASSES: f32 = 20.0;

/// The amount of a whole pass. With 1, vertices that take the place of their neighbors would swap with them forever.
const PASS: f32 = 0.5;

/// How many passes there are between two places that a filter can go back to.
const STEP: usize = 10;

/// Changes a whole surface. It gives the new place of each vertex, as if nothing was protected.
pub type FilterEffect = fn(&FilterInput) -> Vec<Vec3>;

/// How a filter goes from nothing to its amount.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FilterWay {
    /// At once, from the surface before it. Its amount can be below 0, to do the opposite.
    #[default]
    AtOnce,
    /// Pass after pass, each one from the surface that the one before left. The amount of a pass goes from 0 to a half.
    ByPasses,
}

/// What a filter starts from.
pub struct FilterInput<'a> {
    /// Before the filter.
    pub mesh: &'a EditMesh,
    pub topology: &'a Topology,
    /// Where each vertex is after the passes before this one.
    pub places: &'a [Vec3],
    /// Where the surface looks there, with a length of 1.
    pub normals: &'a [Vec3],
    /// The group of each face. Those of 0 are in none.
    pub groups: &'a [i32],
    /// What it is done around.
    pub center: Vec3,
    /// From the middle of the mesh to the corner of a box around it.
    pub size: f32,
    pub amount: f32,
    /// Another one gives another chance.
    pub seed: u32,
    /// See [`smoothed`](Self::smoothed).
    smooth: &'a OnceLock<Vec<Vec3>>,
}

/// What a filter does and to what, whatever its amount.
#[derive(Clone, Debug)]
pub struct SculptFilter {
    pub effect: FilterEffect,
    pub way: FilterWay,
    pub center: Vec3,
    pub seed: u32,
    /// The directions that a vertex can go along.
    pub axes: [bool; 3],
    /// Goes from the mesh to these axes.
    pub to_axes: Mat3,
    /// How much each vertex can move, from 0 to 1.
    pub free: Vec<f32>,
    /// The group of each face.
    pub groups: Vec<i32>,
}

/// A filter whose amount can change, such as while the user moves the mouse.
pub struct FilterWork {
    filter: SculptFilter,
    mesh: Arc<EditMesh>,
    topology: Arc<Topology>,
    size: f32,
    /// Before the filter, then after each [`STEP`] passes.
    kept: Vec<Shape>,
    /// How many whole passes are done.
    done: usize,
    /// After them.
    now: Shape,
    /// See [`smoothed`](FilterInput::smoothed).
    smooth: OnceLock<Vec<Vec3>>,
}

/// A surface while it changes.
#[derive(Clone)]
struct Shape {
    /// Where each vertex is.
    places: Vec<Vec3>,
    /// Where the surface looks there, with a length of 1.
    normals: Vec<Vec3>,
}

impl Shape {
    /// A surface with its vertices at some places.
    ///
    /// # Arguments
    ///
    /// * `places` - The places.
    /// * `mesh` - Has the faces.
    /// * `topology` - What is around each element of the mesh.
    fn new(places: Vec<Vec3>, mesh: &EditMesh, topology: &Topology) -> Self {
        let faces = in_parallel(mesh.count(Domain::Face), |face| {
            let corners = mesh.face(face as u32);
            let corners = corners.vertices().map(|vertex| places[vertex as usize]);
            newell_normal(corners).normalize_or_zero()
        });
        let normals = in_parallel(places.len(), |vertex| {
            let around = topology.vertex_faces(vertex as u32);
            let normals = around.map(|face| faces[face as usize]);
            normals.sum::<Vec3>().normalize_or_zero()
        });
        Self { places, normals }
    }
}

impl FilterWork {
    /// A filter that did nothing yet.
    ///
    /// # Arguments
    ///
    /// * `filter` - What it does.
    /// * `mesh` - What it changes.
    /// * `topology` - What is around each element of the mesh.
    pub fn new(filter: SculptFilter, mesh: Arc<EditMesh>, topology: Arc<Topology>) -> Self {
        let far = Vec3::splat(f32::INFINITY);
        let places = mesh.positions().iter();
        let [low, high] = places.fold([far, -far], |[low, high], place| {
            [low.min(*place), high.max(*place)]
        });
        let now = Shape::new(mesh.positions().to_vec(), &mesh, &topology);
        Self {
            filter,
            size: (high - low).length() / 2.0,
            kept: vec![now.clone()],
            done: 0,
            now,
            smooth: OnceLock::new(),
            mesh,
            topology,
        }
    }

    /// Where each vertex is with an amount. This is the same whatever the amounts before.
    ///
    /// # Arguments
    ///
    /// * `amount` - The amount. 1 is what a user usually wants at most.
    pub fn go_to(&mut self, amount: f32) -> Vec<Vec3> {
        if self.filter.way == FilterWay::AtOnce {
            return self.pass(amount);
        }
        let passes = amount.max(0.0) * PASSES;
        self.go_through(passes.floor() as usize);
        match passes.fract() {
            0.0 => self.now.places.clone(),
            rest => self.pass(rest * PASS),
        }
    }

    /// Does whole passes, or takes them back. This starts again from the last places that were kept before, for the user
    /// not to wait when they go back.
    ///
    /// # Arguments
    ///
    /// * `whole` - How many there are then.
    fn go_through(&mut self, whole: usize) {
        if whole < self.done {
            let step = whole / STEP;
            self.kept.truncate(step + 1);
            self.now = self.kept[step].clone();
            self.done = step * STEP;
        }
        while self.done < whole {
            self.now = Shape::new(self.pass(PASS), &self.mesh, &self.topology);
            self.done += 1;
            if self.done.is_multiple_of(STEP) {
                self.kept.push(self.now.clone());
            }
        }
    }

    /// Where each vertex is after another pass. Those that would be nowhere stay where they are.
    ///
    /// # Arguments
    ///
    /// * `amount` - The one of this pass.
    fn pass(&self, amount: f32) -> Vec<Vec3> {
        let new = (self.filter.effect)(&FilterInput {
            mesh: &self.mesh,
            topology: &self.topology,
            places: &self.now.places,
            normals: &self.now.normals,
            groups: &self.filter.groups,
            center: self.filter.center,
            size: self.size,
            amount,
            seed: self.filter.seed,
            smooth: &self.smooth,
        });
        let is_whole = self.filter.axes == [true; 3];
        let axes = Vec3::from(self.filter.axes.map(|is_on| f32::from(u8::from(is_on))));
        let kept = self.filter.to_axes.inverse() * Mat3::from_diagonal(axes) * self.filter.to_axes;
        in_parallel(new.len(), |vertex| {
            let place = self.now.places[vertex];
            let motion = (new[vertex] - place) * self.filter.free[vertex];
            let new = place + if is_whole { motion } else { kept * motion };
            if new.is_finite() { new } else { place }
        })
    }
}

impl FilterInput<'_> {
    /// Computes something for each vertex, several at once.
    ///
    /// # Arguments
    ///
    /// * `compute` - Gives it for a vertex.
    pub fn each<T: Send>(&self, compute: impl Fn(u32) -> T + Sync) -> Vec<T> {
        in_parallel(self.places.len(), |vertex| compute(vertex as u32))
    }

    /// The mean of some values around a vertex, or its own one at a corner of the border. On the border of the surface,
    /// only the vertices of the border count, for it to keep its shape.
    ///
    /// # Arguments
    ///
    /// * `values` - The one of each vertex.
    /// * `vertex` - The vertex.
    pub fn around(&self, values: &[Vec3], vertex: u32) -> Vec3 {
        let middle = middle_around(self.mesh, self.topology, vertex, values);
        middle.unwrap_or(values[vertex as usize])
    }

    /// The middle of the neighbors of a vertex along the border between groups. `None` if the vertex is not on it, or if
    /// it is on the border of the mesh too, that keeps its shape.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn along_groups(&self, vertex: u32) -> Option<Vec3> {
        middle_along_groups(self.mesh, self.topology, self.groups, vertex, self.places)
    }

    /// Where each vertex would be on a smoother surface. This is only computed once for a filter that is done
    /// [at once](FilterWay::AtOnce), so it must always ask for the same number of passes.
    ///
    /// # Arguments
    ///
    /// * `passes` - How many times to smooth it.
    pub fn smoothed(&self, passes: usize) -> &[Vec3] {
        self.smooth.get_or_init(|| {
            let mut smooth = self.places.to_vec();
            for _ in 0..passes {
                smooth = self.each(|vertex| self.around(&smooth, vertex));
            }
            smooth
        })
    }
}
