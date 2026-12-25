//! Cuts a face along lines that go inside of it.

mod islands;
mod tracer;

use crate::patchwork::Around;
use edit_mesh_types::Mix;
use glam::Vec2;
use islands::link_islands;
use mesh_tools_types::FlatFace;
use std::collections::{BTreeMap, HashMap, HashSet};
use tracer::Tracer;

/// Edges, as the other ends of those of each vertex.
#[derive(Clone, Debug, Default)]
pub struct Lines(BTreeMap<u32, Vec<u32>>);

impl Lines {
    /// Adds an edge, if it is not there yet.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its vertices.
    pub fn add(&mut self, ends: [u32; 2]) {
        let [a, b] = ends;
        if a == b || self.others(a).contains(&b) {
            return;
        }
        self.0.entry(a).or_default().push(b);
        self.0.entry(b).or_default().push(a);
    }

    /// Takes an edge away.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its vertices.
    pub fn remove(&mut self, ends: [u32; 2]) {
        let [a, b] = ends;
        for [from, to] in [[a, b], [b, a]] {
            if let Some(others) = self.0.get_mut(&from) {
                others.retain(|other| *other != to);
            }
        }
        self.0.retain(|_, others| !others.is_empty());
    }

    /// Whether there is no edge.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The vertices that have edges.
    pub fn vertices(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.keys().copied()
    }

    /// Each edge once, from its lowest end.
    pub fn edges(&self) -> impl Iterator<Item = [u32; 2]> + '_ {
        let sides = self.0.iter();
        let sides = sides.flat_map(|(start, ends)| ends.iter().map(|end| [*start, *end]));
        sides.filter(|[start, end]| start < end)
    }

    /// The other ends of the edges of a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn others(&self, vertex: u32) -> &[u32] {
        self.0.get(&vertex).map_or(&[], Vec::as_slice)
    }

    /// Takes away the lines that stop somewhere.
    ///
    /// # Arguments
    ///
    /// * `is_corner` - Tells whether a line can stop at a vertex.
    pub fn trim(&mut self, is_corner: impl Fn(u32) -> bool) {
        let is_end = |vertex: &u32, others: &[u32]| others.len() == 1 && !is_corner(*vertex);
        let ends = self
            .0
            .iter()
            .filter(|(vertex, others)| is_end(vertex, others));
        let mut waiting: Vec<_> = ends.map(|(vertex, _)| *vertex).collect();
        while let Some(end) = waiting.pop() {
            let others = self.0.remove(&end).unwrap_or_default();
            let Some(other) = others.first().copied() else {
                continue;
            };
            let Some(others) = self.0.get_mut(&other) else {
                continue;
            };
            others.retain(|vertex| *vertex != end);
            if is_end(&other, others) {
                waiting.push(other);
            }
        }
    }
}

/// Cuts a face along lines. Those that stop inside of it are left out, and closed ones get two links
/// to the others. There is a single part if the lines cannot cut it.
///
/// # Arguments
///
/// * `face` - The face, as it is seen.
/// * `around` - Its corners.
/// * `lines` - The lines. They only touch at their ends.
/// * `place` - Gives where a vertex is seen.
pub fn slice(
    face: &FlatFace,
    around: Around,
    mut lines: Lines,
    place: impl Fn(u32) -> Vec2,
) -> Vec<Around> {
    let corners: HashSet<_> = around.iter().map(|(vertex, _)| *vertex).collect();
    let nexts = around.iter().cycle().skip(1);
    for (a, b) in around.iter().zip(nexts) {
        lines.remove([a.0, b.0]);
    }
    lines.trim(|vertex| corners.contains(&vertex));
    if lines.is_empty() {
        return vec![around];
    }
    link_islands(&around, &mut lines, &place);
    let mut mixes: HashMap<u32, Mix> = around.iter().cloned().collect();
    for vertex in lines.vertices() {
        mixes.entry(vertex).or_insert_with(|| {
            let corners = around.iter().map(|(_, mix)| mix.clone());
            Mix::blend(corners.zip(face.weights(place(vertex))))
        });
    }
    let parts = Tracer::new(&around, &lines, &place).parts();
    match parts.iter().all(|part| is_simple(part, &place)) {
        true => {
            let parts = parts.into_iter();
            let with_mix = |vertex: u32| (vertex, mixes[&vertex].clone());
            let parts = parts.map(|part| part.into_iter().map(with_mix).collect());
            parts.collect()
        }
        false => vec![around],
    }
}

/// Whether a part does not touch itself, and turns like the face.
///
/// # Arguments
///
/// * `part` - The vertices around it.
/// * `place` - Gives where a vertex is seen.
fn is_simple(part: &[u32], place: impl Fn(u32) -> Vec2) -> bool {
    let vertices: HashSet<_> = part.iter().collect();
    let Some(first) = part.first().map(|vertex| place(*vertex)) else {
        return false;
    };
    let sides = part.windows(2).map(|side| {
        let [a, b] = [side[0], side[1]].map(|vertex| place(vertex) - first);
        a.perp_dot(b)
    });
    part.len() > 2 && vertices.len() == part.len() && sides.sum::<f32>() >= 0.0
}
