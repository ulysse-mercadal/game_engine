use edit_mesh_types::{Domain, EditMesh};
use glam::DVec3;
use mesh_tools_types::vertex_areas;

/// How much farther from its middle a shape can go, compared to the first one. A rough shape has a few
/// vertices that would go away from the others for ever.
const FARTHEST: f64 = 1.1;

/// How large a closed mesh has to stay.
pub struct Size<'a> {
    volume: f64,
    middle: DVec3,
    /// From the middle to the farthest vertex.
    radius: f64,
    /// How much each vertex can move.
    weights: &'a [f32],
    /// Whether they all move as much, so that the whole mesh can move too.
    is_free: bool,
    /// 1 for each axis along which vertices can move, and 0 for the others.
    axes: DVec3,
}

impl<'a> Size<'a> {
    /// The one of a mesh. `None` if it is flat.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `weights` - How much each vertex can move.
    /// * `axes` - Whether vertices can move along each axis. One of them is enough.
    pub fn new(mesh: &EditMesh, weights: &'a [f32], axes: [bool; 3]) -> Option<Self> {
        const FLAT: f64 = 1e-9;
        let middle = middle(mesh, &vertex_areas(mesh));
        let size = Self {
            volume: volume(mesh),
            middle,
            radius: radius(mesh, middle),
            weights,
            is_free: weights.iter().all(|weight| *weight == weights[0]),
            axes: DVec3::from(axes.map(|is_free| f64::from(u8::from(is_free)))),
        };
        (size.volume.abs() > size.radius.powi(3) * FLAT).then_some(size)
    }

    /// Gives back its size to a mesh that was just smoothed. If no shape of this volume is as smooth without
    /// going too far, it becomes the smoothest one on the way there, and this returns `false`.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `last` - The one before, that has the right size.
    pub fn keep(&self, mesh: &mut EditMesh, last: &EditMesh) -> bool {
        /// Each one makes what is not known half as large.
        const TRIES: u32 = 12;
        let areas = vertex_areas(last);
        if self.give(mesh, &areas) {
            return true;
        }
        let end = mesh.clone();
        let mut best = last.clone();
        let [mut low, mut high] = [0.0, 1.0];
        for _ in 0..TRIES {
            let amount = f32::midpoint(low, high);
            let mut between = last.clone();
            let places = between.positions_mut().iter_mut().zip(end.positions());
            places.for_each(|(place, end)| *place += (*end - *place) * amount);
            if self.give(&mut between, &areas) {
                low = amount;
                best = between;
            } else {
                high = amount;
            }
        }
        *mesh = best;
        false
    }

    /// Makes a mesh larger or smaller, from its middle, for it to have the right volume. Returns whether it has
    /// it without going too far. The mesh stays as it is if it cannot.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `areas` - How much each vertex counts in the middle.
    fn give(&self, mesh: &mut EditMesh, areas: &[f64]) -> bool {
        /// The volume is not a straight line of the size when some vertices are held.
        const MOST_STEPS: u32 = 20;
        /// How close to the volume is enough, compared to it.
        const PRECISION: f64 = 1e-5;
        let middle = middle(mesh, areas);
        let mut grown = mesh.clone();
        for _ in 0..MOST_STEPS {
            let current = volume(&grown);
            let missing = self.volume - current;
            if missing.abs() <= self.volume.abs() * PRECISION {
                if self.is_free {
                    self.center(&mut grown);
                }
                let is_near = radius(&grown, self.middle) <= self.radius * FARTHEST;
                if is_near {
                    *mesh = grown;
                }
                return is_near;
            }
            let is_close = missing.abs() < self.volume.abs() / 2.0;
            let growth = match is_close {
                true => missing / self.slope(&grown, middle),
                false => (self.volume / current).powf(1.0 / self.axes.element_sum()) - 1.0,
            };
            if !growth.is_finite() || growth <= -1.0 {
                return false;
            }
            for (place, weight) in grown.positions_mut().iter_mut().zip(self.weights) {
                let from_middle = (place.as_dvec3() - middle) * self.axes;
                *place += (from_middle * growth * f64::from(*weight)).as_vec3();
            }
        }
        false
    }

    /// Puts the middle of a mesh back where it was: each step would move it a little.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn center(&self, mesh: &mut EditMesh) {
        let way = (self.middle - middle(mesh, &vertex_areas(mesh))) * self.axes;
        let places = mesh.positions_mut().iter_mut();
        places.for_each(|place| *place += way.as_vec3());
    }

    /// How fast the volume of a mesh grows with its size.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `middle` - The place that it grows from.
    fn slope(&self, mesh: &EditMesh, middle: DVec3) -> f64 {
        let slopes = (0..).zip(mesh.faces()).map(|(index, face)| {
            let gain = mesh.face_area_normal(index).as_dvec3() / 2.0 / face.len() as f64;
            let slopes = face.vertices().map(|vertex| {
                let from_middle = (mesh.position(vertex).as_dvec3() - middle) * self.axes;
                gain.dot(from_middle) * f64::from(self.weights[vertex as usize])
            });
            slopes.sum::<f64>()
        });
        slopes.sum()
    }
}

/// The middle of a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `areas` - How much each vertex counts.
fn middle(mesh: &EditMesh, areas: &[f64]) -> DVec3 {
    let places = mesh.positions().iter().zip(areas);
    let sum: DVec3 = places.map(|(place, area)| place.as_dvec3() * *area).sum();
    sum / areas.iter().sum::<f64>().max(f64::MIN_POSITIVE)
}

/// How far the farthest vertex of a mesh is.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `middle` - Where to start from.
fn radius(mesh: &EditMesh, middle: DVec3) -> f64 {
    let distances = mesh
        .positions()
        .iter()
        .map(|it| it.as_dvec3().distance(middle));
    distances.fold(0.0, f64::max)
}

/// The volume that a closed mesh has inside, negative if its faces look inside.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn volume(mesh: &EditMesh) -> f64 {
    let from = mesh
        .positions()
        .first()
        .copied()
        .unwrap_or_default()
        .as_dvec3();
    let faces = 0..mesh.count(Domain::Face) as u32;
    let volumes = faces.flat_map(|face| {
        let vertices: Vec<_> = mesh.face(face).vertices().collect();
        let triangles = mesh.face_triangles(face).into_iter();
        let triangles = triangles.map(|corners| {
            let [a, b, c] = corners.map(|corner| mesh.position(vertices[corner]).as_dvec3() - from);
            a.dot(b.cross(c)) / 6.0
        });
        triangles.collect::<Vec<_>>()
    });
    volumes.sum()
}
