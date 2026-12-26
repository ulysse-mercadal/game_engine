use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, names};
use glam::{BVec3, Vec3};
use mesh_tools_types::Nearest;
use std::collections::BTreeMap;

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

    /// Gives the vertices of the other side the places of those that moved. Returns the selected vertices, with
    /// those that follow one of them.
    ///
    /// If the user selected a vertex and the opposite one, the one that leads is on the side towards which the
    /// selection is, on the whole. The other one goes the opposite way. A vertex that they did not select never
    /// leads one that they did. Hidden vertices do not follow.
    ///
    /// # Arguments
    ///
    /// * `old` - The mesh before the change.
    /// * `new` - The same mesh with vertices that moved.
    /// * `selected` - Whether each vertex is selected.
    pub(crate) fn follow(self, old: &EditMesh, new: &mut EditMesh, selected: &[bool]) -> Vec<bool> {
        let axes = BVec3::new(self.x, self.y, self.z);
        let mut follows = selected.to_vec();
        if !axes.any() {
            return follows;
        }
        let before = old.positions();
        let hidden = old.values::<bool>(Domain::Vertex, names::HIDDEN);
        let after = new.positions_mut();
        let chosen = before.iter().zip(selected).filter(|(_, is_in)| **is_in);
        let sum: Vec3 = chosen.map(|(place, _)| *place).sum();
        let is_below = sum.cmplt(Vec3::splat(-Self::CLOSE));
        let side = Vec3::select(is_below, Vec3::NEG_ONE, Vec3::ONE);
        let to_side = |place: Vec3| {
            let is_across = axes & (place * side).cmplt(Vec3::splat(-Self::CLOSE));
            Vec3::select(is_across, Vec3::NEG_ONE, Vec3::ONE)
        };
        let moves = |vertex: &usize| selected[*vertex] || before[*vertex] != after[*vertex];
        let moving = (0..before.len()).filter(moves);
        let moving = moving.map(|vertex| (before[vertex] * to_side(before[vertex]), vertex as u32));
        let mut sides = BTreeMap::<_, Vec<_>>::new();
        for (place, vertex) in moving {
            let side = to_side(before[vertex as usize]).cmplt(Vec3::ZERO).bitmask();
            let sides = sides.entry((!selected[vertex as usize], side));
            sides.or_default().push((place, vertex));
        }
        let leaders = leaders(sides);
        let places = leaders.iter().map(|(place, vertex)| {
            let to_side = to_side(before[*vertex as usize]);
            let new = after[*vertex as usize] * to_side;
            match self.stays_on_side {
                true => on_side(*place * side, new * side, axes) * side,
                false => new,
            }
        });
        let places: Vec<_> = places.collect();
        for ((_, vertex), place) in leaders.iter().zip(&places) {
            let vertex = *vertex as usize;
            after[vertex] = *place * to_side(before[vertex]);
        }
        let ranks = leaders.iter().zip(0..);
        let ranks = Nearest::new(ranks.map(|((place, _), rank)| (*place, rank)).collect());
        for (vertex, place) in before.iter().enumerate() {
            let is_still = !selected[vertex] && hidden.is_some_and(|hidden| hidden[vertex]);
            let mirror = to_side(*place);
            let rank = ranks.find(*place * mirror, Self::CLOSE);
            let Some(rank) = rank.filter(|_| !is_still) else {
                continue;
            };
            let leader = leaders[rank as usize].1 as usize;
            if to_side(before[leader]) != mirror {
                after[vertex] = places[rank as usize] * mirror;
                follows[vertex] |= selected[leader];
            }
        }
        follows
    }
}

/// The vertices that lead those of the other sides. At a place, they are all on the same side.
///
/// # Arguments
///
/// * `sides` - The vertices that moved, with their places on the side that leads. They are by side, a number,
///   from those that lead first. The selected ones are before the others.
fn leaders(sides: BTreeMap<(bool, u32), Vec<(Vec3, u32)>>) -> Vec<(Vec3, u32)> {
    let mut leaders: Vec<(u32, (Vec3, u32))> = Vec::new();
    for ((_, side), vertices) in sides {
        let others = leaders.iter().filter(|(other, _)| *other != side);
        let others = Nearest::new(others.map(|(_, leader)| *leader).collect());
        let is_free = |(place, _): &(Vec3, u32)| others.find(*place, Symmetry::CLOSE).is_none();
        let vertices = vertices.into_iter().filter(is_free);
        leaders.extend(vertices.map(|vertex| (side, vertex)));
    }
    leaders.into_iter().map(|(_, leader)| leader).collect()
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
