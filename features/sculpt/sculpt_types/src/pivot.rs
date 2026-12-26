use crate::SculptInput;
use glam::Vec3;

/// Closer than this to the middle, as a part of the size of the mesh, a place is on both sides of a mirror.
const MIDDLE: f32 = 1e-5;

/// A sculpture, for what looks for its pivot.
pub struct PivotInput<'a> {
    pub sculpture: &'a SculptInput<'a>,
    /// See [`free`](SculptInput::free).
    pub free: Vec<f32>,
    /// Along which axes what moves is in two parts, one for each side of a mirror. The pivot is then in the first one.
    is_apart: [bool; 3],
}

impl<'a> PivotInput<'a> {
    /// Looks for what moves.
    ///
    /// # Arguments
    ///
    /// * `sculpture` - The sculpture.
    /// * `mirror` - Along which axes the other side does the same.
    pub fn new(sculpture: &'a SculptInput<'a>, mirror: [bool; 3]) -> Self {
        let free = sculpture.free(None);
        let is_apart = [0, 1, 2].map(|axis| mirror[axis] && is_apart(sculpture, &free, axis));
        Self {
            sculpture,
            free,
            is_apart,
        }
    }

    /// Whether a place is in the part that has the pivot. What a mirror does to the other part is not there.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    pub fn counts(&self, place: Vec3) -> bool {
        (0..3).all(|axis| !self.is_apart[axis] || place[axis] > 0.0)
    }
}

/// Whether there is something that moves on both sides of the middle, and nothing from one to the other.
///
/// # Arguments
///
/// * `sculpture` - The sculpture.
/// * `free` - How much each vertex can move.
/// * `axis` - The number of the axis that goes from a side to the other.
fn is_apart(sculpture: &SculptInput, free: &[f32], axis: usize) -> bool {
    let middle = middle_of(sculpture.mesh.positions());
    let side = |vertex: u32| {
        let place = sculpture.mesh.position(vertex)[axis];
        let is_free = free[vertex as usize] > 0.0;
        is_free.then_some(if place.abs() <= middle {
            0.0
        } else {
            place.signum()
        })
    };
    let has = |wanted: f32| (0..free.len() as u32).any(|vertex| side(vertex) == Some(wanted));
    let joins = |[a, b]: &[u32; 2]| {
        let ends = side(*a).zip(side(*b));
        ends.is_some_and(|(a, b)| a != b)
    };
    has(1.0) && has(-1.0) && !has(0.0) && !sculpture.mesh.edges().iter().any(joins)
}

/// How far from the middle a vertex is still on both sides of a mirror.
///
/// # Arguments
///
/// * `places` - Where all the vertices are.
pub(crate) fn middle_of(places: &[Vec3]) -> f32 {
    let size = places.iter().map(|place| place.abs().max_element());
    size.fold(0.0, f32::max) * MIDDLE
}
