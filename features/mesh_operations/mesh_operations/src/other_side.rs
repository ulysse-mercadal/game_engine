use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use glam::{BVec3, Vec3};
use mesh_tools_types::Nearest;

/// Changes the other side of the mesh in the same way, across planes that go through its origin.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
pub struct Symmetry {
    /// Changes the vertices that have the opposite X.
    pub x: bool,
    /// Changes the vertices that have the opposite Y.
    pub y: bool,
    /// Changes the vertices that have the opposite Z.
    pub z: bool,
    /// Vertices do not go across the planes, and those that are on one stay on it.
    pub stays_on_side: bool,
}

impl Default for Symmetry {
    fn default() -> Self {
        Self {
            x: false,
            y: false,
            z: false,
            stays_on_side: true,
        }
    }
}

impl Symmetry {
    /// How far from its place a vertex of the other side can be.
    const CLOSE: f32 = 1e-4;

    /// Gives the vertices of the other side the places of those that moved.
    ///
    /// The side that leads is the one where most of the selection is. If the user selected both, the other
    /// one still goes the opposite way.
    ///
    /// # Arguments
    ///
    /// * `old` - The mesh before the change.
    /// * `new` - The same mesh with vertices that moved.
    /// * `selected` - Whether each vertex is selected.
    pub(crate) fn follow(self, old: &EditMesh, new: &mut EditMesh, selected: &[bool]) {
        let axes = BVec3::new(self.x, self.y, self.z);
        if !axes.any() {
            return;
        }
        let before = old.positions();
        let after = new.positions_mut();
        let chosen = before.iter().zip(selected).filter(|(_, is_in)| **is_in);
        let sum: Vec3 = chosen.map(|(place, _)| *place).sum();
        let side = Vec3::select(
            sum.cmplt(Vec3::splat(-Self::CLOSE)),
            Vec3::NEG_ONE,
            Vec3::ONE,
        );
        let moves =
            |vertex: usize, after: &[Vec3]| selected[vertex] || before[vertex] != after[vertex];
        let known = (0..before.len()).filter(|vertex| moves(*vertex, after));
        let leaders: Vec<_> = known
            .map(|vertex| (before[vertex], vertex as u32))
            .collect();
        if self.stays_on_side {
            for (place, vertex) in &leaders {
                let new = &mut after[*vertex as usize];
                *new = on_side(*place * side, *new * side, axes) * side;
            }
        }
        let leaders = Nearest::new(leaders);
        for (vertex, place) in before.iter().enumerate() {
            let follows = axes & (*place * side).cmplt(Vec3::splat(-Self::CLOSE));
            let mirror = Vec3::select(follows, Vec3::NEG_ONE, Vec3::ONE);
            if follows.any()
                && let Some(leader) = leaders.find(*place * mirror, Self::CLOSE)
            {
                after[vertex] = after[leader as usize] * mirror;
            }
        }
    }
}

/// Keeps a place on the side of the planes where it was, or on them.
///
/// # Arguments
///
/// * `old` - Where it was. The side that leads is the one above 0.
/// * `new` - Where it goes.
/// * `axes` - The axes that have a plane.
fn on_side(old: Vec3, new: Vec3, axes: BVec3) -> Vec3 {
    let close = Vec3::splat(Symmetry::CLOSE);
    let was_on = old.abs().cmple(close);
    let crosses = old.cmpgt(close) & new.cmplt(Vec3::ZERO);
    Vec3::select(axes & (was_on | crosses), Vec3::ZERO, new)
}
