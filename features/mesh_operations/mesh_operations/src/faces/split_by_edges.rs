use crate::common::{agreeing, selected};
use crate::patchwork::{Around, Patchwork};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Mix, Topology};
use engine_api::ecs::Component;
use glam::{Vec2, Vec3};
use mesh_tools_types::FlatFace;
use modeling_types::{Operation, OperationError};
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

/// Cuts the selected faces along the selected edges that are inside of them: lines that link their
/// corners, and have no face yet.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.split_by_edges")]
pub struct SplitByEdges;

impl Operation for SplitByEdges {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let is_alone = |edge: &u32| topology.edge_corners(*edge).is_empty();
        let mut lines = Lines::default();
        for edge in selection.elements(Domain::Edge).filter(is_alone) {
            lines.add(mesh.edges()[edge as usize]);
        }
        lines.trim(|vertex| !topology.vertex_corners(vertex).is_empty());
        let mut patchwork = Patchwork::new(mesh);
        let mut is_changed = false;
        for face in selection.elements(Domain::Face) {
            let parts = cut(mesh, &lines, patchwork.around(face));
            if parts.len() > 1 {
                patchwork.replace(face, parts);
                is_changed = true;
            }
        }
        match is_changed {
            true => Ok(agreeing(patchwork.finish())),
            false => Err(OperationError::new(
                "no selected edge goes across a selected face",
            )),
        }
    }
}

/// Edges, as the other ends of those of each vertex.
#[derive(Default)]
struct Lines(HashMap<u32, Vec<u32>>);

impl Lines {
    /// Adds an edge.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its vertices.
    fn add(&mut self, ends: [u32; 2]) {
        let [a, b] = ends;
        self.0.entry(a).or_default().push(b);
        self.0.entry(b).or_default().push(a);
    }

    /// The other ends of the edges of a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn others(&self, vertex: u32) -> &[u32] {
        self.0.get(&vertex).map_or(&[], Vec::as_slice)
    }

    /// Takes away the lines that stop somewhere.
    ///
    /// # Arguments
    ///
    /// * `is_corner` - Tells whether a line can stop at a vertex.
    fn trim(&mut self, is_corner: impl Fn(u32) -> bool) {
        let is_end = |vertex: &u32, others: &[u32]| others.len() == 1 && !is_corner(*vertex);
        let ends = self
            .0
            .iter()
            .filter(|(vertex, others)| is_end(vertex, others));
        let mut waiting: Vec<_> = ends.map(|(vertex, _)| *vertex).collect();
        while let Some(end) = waiting.pop() {
            let Some([other]) = self.0.remove(&end).as_deref().map(|it| [it[0]]) else {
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

    /// The lines that are linked to the corners of a face and go inside of it.
    ///
    /// # Arguments
    ///
    /// * `around` - The corners.
    /// * `is_inside` - Tells whether an edge is inside of the face, from its ends.
    fn inside(&self, around: &Around, is_inside: impl Fn([u32; 2]) -> bool) -> Self {
        let corners: HashSet<_> = around.iter().map(|(vertex, _)| *vertex).collect();
        let mut found = Self::default();
        let mut waiting: Vec<_> = around.iter().map(|(vertex, _)| *vertex).collect();
        let mut is_known = corners.clone();
        while let Some(vertex) = waiting.pop() {
            let others = self.others(vertex).iter().copied();
            for other in others.filter(|other| is_inside([vertex, *other])) {
                found.0.entry(vertex).or_default().push(other);
                waiting.extend(is_known.insert(other).then_some(other));
            }
        }
        found.trim(|vertex| corners.contains(&vertex));
        found
    }
}

/// Cuts a face along lines. There is a single part if they cannot cut it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `lines` - The lines.
/// * `around` - The corners of the face.
fn cut(mesh: &EditMesh, lines: &Lines, around: Around) -> Vec<Around> {
    if around
        .iter()
        .all(|(vertex, _)| lines.others(*vertex).is_empty())
    {
        return vec![around];
    }
    let points: Vec<Vec3> = around.iter().map(|(it, _)| mesh.position(*it)).collect();
    let face = FlatFace::new(&points);
    let place = |vertex: u32| face.flatten(mesh.position(vertex));
    let lines = lines.inside(&around, |ends| {
        let [a, b] = ends.map(place);
        face.contains(a.midpoint(b))
    });
    let mut mixes: HashMap<u32, Mix> = around.iter().cloned().collect();
    for vertex in lines.0.keys() {
        mixes.entry(*vertex).or_insert_with(|| {
            let corners = around.iter().map(|(_, mix)| mix.clone());
            Mix::blend(corners.zip(face.weights(place(*vertex))))
        });
    }
    let parts = Tracer::new(&around, &lines, place).parts();
    let is_simple = |part: &Vec<u32>| {
        let vertices: HashSet<_> = part.iter().collect();
        part.len() > 2 && vertices.len() == part.len()
    };
    match parts.iter().all(is_simple) {
        true => {
            let parts = parts.into_iter();
            let with_mix = |vertex: u32| (vertex, mixes[&vertex].clone());
            let parts = parts.map(|part| part.into_iter().map(with_mix).collect());
            parts.collect()
        }
        false => vec![around],
    }
}

/// Follows the sides of the parts of a face.
struct Tracer<'a, P> {
    /// The sides and the lines, in the direction that a part on their left follows them.
    sides: Vec<[u32; 2]>,
    /// The ones that start at each vertex.
    from: HashMap<u32, Vec<usize>>,
    place: P,
    lines: &'a Lines,
}

impl<'a, P: Fn(u32) -> Vec2> Tracer<'a, P> {
    /// Lists the sides of a face, and the lines in both directions.
    ///
    /// # Arguments
    ///
    /// * `around` - The corners of the face.
    /// * `lines` - The lines inside of it.
    /// * `place` - Gives where a vertex is seen.
    fn new(around: &Around, lines: &'a Lines, place: P) -> Self {
        let nexts = around.iter().cycle().skip(1);
        let sides = around.iter().zip(nexts).map(|(a, b)| [a.0, b.0]);
        let both = lines.0.iter();
        let both = both.flat_map(|(start, ends)| ends.iter().map(|end| [*start, *end]));
        let sides: Vec<_> = sides.chain(both).collect();
        let mut from: HashMap<_, Vec<_>> = HashMap::new();
        for (index, [start, _]) in sides.iter().enumerate() {
            from.entry(*start).or_default().push(index);
        }
        Self {
            sides,
            from,
            place,
            lines,
        }
    }

    /// The vertices around each part.
    fn parts(&self) -> Vec<Vec<u32>> {
        let mut parts = Vec::new();
        let mut is_used = vec![false; self.sides.len()];
        for first in 0..self.sides.len() {
            let mut part = Vec::new();
            let mut side = first;
            while !std::mem::replace(&mut is_used[side], true) {
                part.push(self.sides[side][0]);
                side = self.next(side);
            }
            parts.extend((!part.is_empty()).then_some(part));
        }
        parts
    }

    /// The side after another one around the same part: the first one on the right of the way back.
    ///
    /// # Arguments
    ///
    /// * `side` - The side.
    fn next(&self, side: usize) -> usize {
        let [start, end] = self.sides[side];
        let choices = &self.from[&end];
        if self.lines.others(end).is_empty() {
            return choices[0];
        }
        let center = (self.place)(end);
        let back = (self.place)(start) - center;
        let turn = |choice: &usize| {
            let other = self.sides[*choice][1];
            let turn = ((self.place)(other) - center)
                .angle_to(back)
                .rem_euclid(TAU);
            if other == start { TAU } else { turn }
        };
        let best = choices.iter().min_by(|a, b| turn(a).total_cmp(&turn(b)));
        best.copied().unwrap_or(choices[0])
    }
}
