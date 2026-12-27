use crate::around::{is_on_border, middle_along_groups, middle_around};
use crate::cloth::ClothFeel;
use crate::cloth_work::{ClothPull, ClothShape, ClothStep, ClothWeb};
use crate::sculpture::neighbors;
use crate::surface::compute;
use crate::{MeshColors, SculptEdit};
use edit_mesh_types::{Domain, EditMesh, Topology, newell_normal};
use glam::{Mat3, Vec3, Vec4};
use mesh_tools_types::in_parallel;
use std::sync::{Arc, OnceLock};

/// How many passes an amount of 1 is, for a filter that is done again and again.
const PASSES: f32 = 20.0;

/// The amount of a whole pass. With 1, vertices that take the place of their neighbors would swap with them forever.
const PASS: f32 = 0.5;

/// How many passes there are between two places that a filter can go back to.
const STEP: usize = 10;

/// How far cloth goes by itself each pass at most, as a part of the size of the mesh.
const FARTHEST: f32 = 0.1;

/// Gives the new place of each vertex, as if nothing was protected.
pub type ShapeFilter = fn(&FilterInput) -> Vec<Vec3>;

/// Gives the new color of a vertex or of a corner, as if it was not protected.
pub type ColorFilter = fn(&ColorFilterInput) -> Vec4;

/// What pulls the vertices of cloth.
#[derive(Clone, Copy, Debug)]
pub enum ClothFilter {
    /// Gives the speed that a vertex takes each time.
    Push(fn(&FilterInput, u32) -> Vec3),
    /// The cloth gets larger, or smaller for an amount below 0.
    Grow,
}

/// What a filter changes in a whole surface.
#[derive(Clone, Copy, Debug)]
pub enum FilterEffect {
    /// The places of the vertices.
    Shape(ShapeFilter),
    /// The same, for a surface that moves as cloth. This is only for a filter that goes by passes.
    Cloth(ClothFilter),
    /// Their colors.
    Color(ColorFilter),
}

/// How a filter goes from nothing to its amount.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FilterWay {
    /// At once, from the surface before it. Its amount can be below 0, to do the opposite.
    #[default]
    AtOnce,
    /// Pass after pass, each one from the surface that the one before left. The amount of a pass goes from 0 to a half.
    ByPasses,
    /// The same, or passes that do the opposite for an amount below 0. Theirs is then below 0 too.
    ByPassesBothWays,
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
    /// Where things fall, with a length of 1.
    pub down: Vec3,
    /// Where each vertex should be. Empty for a filter that does not ask for it.
    pub goals: &'a [Vec3],
    /// Another one gives another chance.
    pub seed: u32,
    /// See [`smoothed`](Self::smoothed).
    smooth: &'a OnceLock<Vec<Vec3>>,
}

/// A vertex whose color a filter changes, or a corner if it has its own. Each color is as [`names::COLOR`](edit_mesh_types::names::COLOR) says.
#[derive(Clone, Copy, Debug)]
pub struct ColorFilterInput {
    /// After the passes before this one.
    pub now: Vec4,
    /// The mean of the vertices at the other end of the edges, or `now` if there are none.
    pub around: Vec4,
    /// The one that the user paints with, that hides all that is below.
    pub chosen: Vec4,
    pub amount: f32,
}

/// What a filter does and to what, whatever its amount.
#[derive(Clone, Debug)]
pub struct SculptFilter {
    pub effect: FilterEffect,
    pub way: FilterWay,
    pub center: Vec3,
    /// See [`ColorFilterInput::chosen`].
    pub color: Vec4,
    /// What the surface is made of for a filter that moves cloth.
    pub cloth: ClothFeel,
    /// Where things fall, with a length of 1.
    pub down: Vec3,
    /// See [`FilterInput::goals`].
    pub goals: Vec<Vec3>,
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
    ground: Ground,
    state: State,
}

/// What a filter works on, whatever its amount.
struct Ground {
    filter: SculptFilter,
    mesh: Arc<EditMesh>,
    topology: Arc<Topology>,
    size: f32,
    /// See [`smoothed`](FilterInput::smoothed).
    smooth: OnceLock<Vec<Vec3>>,
}

/// What a filter changes, with the passes that are done.
enum State {
    Shape(ShapeFilter, Passes<Shape>),
    Cloth(ClothFilter, ClothWeb, Passes<Draped>),
    Color(ColorFilter, Passes<MeshColors>),
}

/// What a filter gives pass after pass.
struct Passes<T> {
    /// Before the filter, then after each [`STEP`] passes.
    kept: Vec<T>,
    /// How many whole passes are done.
    done: usize,
    /// Whether they do the opposite.
    is_opposite: bool,
    /// After them.
    now: T,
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
        let normals = normals_of(&places, mesh, topology);
        Self { places, normals }
    }
}

/// Where a surface looks at each vertex, with a length of 1.
///
/// # Arguments
///
/// * `places` - Where the vertices are.
/// * `mesh` - Has the faces.
/// * `topology` - What is around each element of the mesh.
fn normals_of(places: &[Vec3], mesh: &EditMesh, topology: &Topology) -> Vec<Vec3> {
    let faces = in_parallel(mesh.count(Domain::Face), |face| {
        let corners = mesh.face(face as u32);
        let corners = corners.vertices().map(|vertex| places[vertex as usize]);
        newell_normal(corners).normalize_or_zero()
    });
    in_parallel(places.len(), |vertex| {
        let around = topology.vertex_faces(vertex as u32);
        let normals = around.map(|face| faces[face as usize]);
        normals.sum::<Vec3>().normalize_or_zero()
    })
}

/// The whole surface as cloth that did not move yet.
///
/// # Arguments
///
/// * `filter` - Says what can move.
/// * `mesh` - The surface.
/// * `topology` - What is around each element of it.
fn hung(filter: &SculptFilter, mesh: &EditMesh, topology: &Topology) -> (ClothWeb, Draped) {
    let normals = normals_of(mesh.positions(), mesh, topology);
    let mut web = ClothWeb::new(mesh.positions());
    let mut cloth = ClothShape::new(mesh.positions());
    let is_pinned = |vertex| filter.cloth.pins_border && is_on_border(topology, vertex);
    let free = (0..).zip(filter.free.iter().copied());
    let free: Vec<_> = free.filter(|(vertex, _)| !is_pinned(*vertex)).collect();
    let new = web.loosen(&free);
    web.link(mesh, topology, &new);
    for vertex in new {
        let twin = mesh.position(vertex).abs();
        web.stir(&mut cloth, vertex, normals[vertex as usize], &[twin]);
    }
    (web, Draped { cloth, normals })
}

/// Cloth while it moves.
#[derive(Clone)]
struct Draped {
    cloth: ClothShape,
    /// Where the surface looks at each vertex, with a length of 1.
    normals: Vec<Vec3>,
}

impl<T: Clone> Passes<T> {
    /// What there is before the first pass.
    ///
    /// # Arguments
    ///
    /// * `start` - It.
    fn new(start: T) -> Self {
        Self {
            kept: vec![start.clone()],
            done: 0,
            is_opposite: false,
            now: start,
        }
    }

    /// What there is with an amount. This is the same whatever the amounts before.
    ///
    /// # Arguments
    ///
    /// * `way` - How the filter goes there.
    /// * `amount` - The amount.
    /// * `pass` - Does a pass, with its own amount.
    /// * `next` - Makes what the next pass starts from.
    fn go_to<U>(
        &mut self,
        way: FilterWay,
        amount: f32,
        pass: impl Fn(&T, f32) -> U,
        next: impl Fn(U) -> T,
    ) -> U {
        if way == FilterWay::AtOnce {
            return pass(&self.now, amount);
        }
        let is_opposite = way == FilterWay::ByPassesBothWays && amount < 0.0;
        if is_opposite != self.is_opposite {
            self.go_through(0, |now| now.clone());
            self.is_opposite = is_opposite;
        }
        let whole = if is_opposite { -PASS } else { PASS };
        let passes = (amount * whole.signum()).max(0.0) * PASSES;
        self.go_through(passes.floor() as usize, |now| next(pass(now, whole)));
        pass(&self.now, passes.fract() * whole)
    }

    /// Does whole passes, or takes them back. This starts again from what was kept before, for the user not to wait when
    /// they go back.
    ///
    /// # Arguments
    ///
    /// * `whole` - How many there are then.
    /// * `pass` - Does one more.
    fn go_through(&mut self, whole: usize, pass: impl Fn(&T) -> T) {
        if whole < self.done {
            let step = whole / STEP;
            self.kept.truncate(step + 1);
            self.now = self.kept[step].clone();
            self.done = step * STEP;
        }
        while self.done < whole {
            self.now = pass(&self.now);
            self.done += 1;
            if self.done.is_multiple_of(STEP) {
                self.kept.push(self.now.clone());
            }
        }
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
        let state = match filter.effect {
            FilterEffect::Shape(effect) => {
                let start = Shape::new(mesh.positions().to_vec(), &mesh, &topology);
                State::Shape(effect, Passes::new(start))
            }
            FilterEffect::Cloth(effect) => {
                let (web, start) = hung(&filter, &mesh, &topology);
                State::Cloth(effect, web, Passes::new(start))
            }
            FilterEffect::Color(effect) => State::Color(effect, Passes::new(MeshColors::of(&mesh))),
        };
        Self {
            ground: Ground {
                filter,
                size: (high - low).length() / 2.0,
                smooth: OnceLock::new(),
                mesh,
                topology,
            },
            state,
        }
    }

    /// What the surface becomes with an amount: where its vertices are, or their colors. This is the same whatever the
    /// amounts before.
    ///
    /// # Arguments
    ///
    /// * `amount` - The amount. 1 is what a user usually wants at most.
    pub fn go_to(&mut self, amount: f32) -> SculptEdit {
        let ground = &self.ground;
        let way = ground.filter.way;
        match &mut self.state {
            State::Shape(effect, passes) => {
                let pass = |now: &Shape, amount| ground.moved(*effect, now, amount);
                let next = |places| Shape::new(places, &ground.mesh, &ground.topology);
                SculptEdit::Places(passes.go_to(way, amount, pass, next))
            }
            State::Cloth(effect, web, passes) => {
                let pass = |now: &Draped, amount| ground.draped(*effect, web, now, amount);
                let next = |cloth: ClothShape| Draped {
                    normals: normals_of(&cloth.places, &ground.mesh, &ground.topology),
                    cloth,
                };
                SculptEdit::Places(passes.go_to(way, amount, pass, next).places)
            }
            State::Color(effect, passes) => {
                let pass = |now: &MeshColors, amount| ground.colored(*effect, now, amount);
                SculptEdit::Colors(passes.go_to(way, amount, pass, |colors| colors))
            }
        }
    }
}

impl Ground {
    /// Where each vertex is after another pass. Those that would be nowhere stay where they are.
    ///
    /// # Arguments
    ///
    /// * `effect` - What the filter does.
    /// * `now` - The surface before it.
    /// * `amount` - The one of this pass.
    fn moved(&self, effect: ShapeFilter, now: &Shape, amount: f32) -> Vec<Vec3> {
        let new = effect(&self.input(&now.places, &now.normals, amount));
        let is_whole = self.filter.axes == [true; 3];
        let kept = self.kept();
        in_parallel(new.len(), |vertex| {
            let place = now.places[vertex];
            let motion = (new[vertex] - place) * self.filter.free[vertex];
            let new = place + if is_whole { motion } else { kept * motion };
            if new.is_finite() { new } else { place }
        })
    }

    /// What a filter starts from for a pass.
    ///
    /// # Arguments
    ///
    /// * `places` - Where each vertex is.
    /// * `normals` - Where the surface looks there.
    /// * `amount` - The one of the pass.
    fn input<'a>(
        &'a self,
        places: &'a [Vec3],
        normals: &'a [Vec3],
        amount: f32,
    ) -> FilterInput<'a> {
        FilterInput {
            mesh: &self.mesh,
            topology: &self.topology,
            places,
            normals,
            groups: &self.filter.groups,
            center: self.filter.center,
            size: self.size,
            amount,
            down: self.filter.down,
            goals: &self.filter.goals,
            seed: self.filter.seed,
            smooth: &self.smooth,
        }
    }

    /// Keeps the part of a motion that goes along the axes of the filter.
    fn kept(&self) -> Mat3 {
        let axes = Vec3::from(self.filter.axes.map(|is_on| f32::from(u8::from(is_on))));
        self.filter.to_axes.inverse() * Mat3::from_diagonal(axes) * self.filter.to_axes
    }

    /// The cloth after another pass.
    ///
    /// # Arguments
    ///
    /// * `effect` - What the filter does.
    /// * `web` - What holds the cloth together.
    /// * `now` - The cloth before it.
    /// * `amount` - The one of this pass. Its vertices only go a part of the way for one that is not whole.
    fn draped(&self, effect: ClothFilter, web: &ClothWeb, now: &Draped, amount: f32) -> ClothShape {
        let whole = PASS.copysign(amount);
        let input = self.input(&now.cloth.places, &now.normals, whole);
        let pull = |vertex| match effect {
            ClothFilter::Push(speed) => ClothPull::Push(speed(&input, vertex)),
            ClothFilter::Grow => ClothPull::Grow(whole / PASSES),
        };
        let step = ClothStep {
            feel: &self.filter.cloth,
            pulls: &compute(web.moving(), |vertex| (vertex, pull(vertex))),
            axes: self.kept(),
            farthest: self.size * FARTHEST,
        };
        let mut cloth = now.cloth.clone();
        web.step(&mut cloth, &step);
        if amount != whole {
            let places = cloth.places.iter_mut().zip(&now.cloth.places);
            places.for_each(|(place, before)| *place = before.lerp(*place, amount / whole));
        }
        cloth
    }

    /// The colors after another pass. What would have none keeps its own.
    ///
    /// # Arguments
    ///
    /// * `effect` - What the filter does.
    /// * `colors` - The colors before it.
    /// * `amount` - The one of this pass.
    fn colored(&self, effect: ColorFilter, colors: &MeshColors, amount: f32) -> MeshColors {
        let means = colors.by_vertex(&self.mesh, &self.topology);
        colors.changed(&self.mesh, |vertex, now| {
            let around = neighbors(&self.mesh, &self.topology, vertex);
            let around = around.map(|next| means[next as usize]);
            let (sum, count) = around.fold((Vec4::ZERO, 0.0), |(sum, count), color| {
                (sum + color, count + 1.0)
            });
            let new = effect(&ColorFilterInput {
                now,
                around: if count > 0.0 { sum / count } else { now },
                chosen: self.filter.color,
                amount,
            });
            let new = now + (new - now) * self.filter.free[vertex as usize];
            if new.is_finite() {
                new.clamp(Vec4::ZERO, Vec4::ONE)
            } else {
                now
            }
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
