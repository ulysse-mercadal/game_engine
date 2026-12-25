//! Removes the edges without length and the faces without area.

use crate::common::{agreeing, selected};
use crate::merge::{gather, middle};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};
use engine_api::ecs::Component;
use mesh_tools_types::{EdgeMarks, Selection, groups, merge};
use modeling_types::{Operation, OperationError};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Removes the selected edges that have no length and the selected faces that have no area. The
/// surface stays closed.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.dissolve_degenerate")]
pub struct DissolveDegenerate {
    /// The length of the longest edge that goes, and the width of the widest face, in meters.
    pub distance: f32,
}

impl Default for DissolveDegenerate {
    fn default() -> Self {
        Self { distance: 0.0001 }
    }
}

impl Operation for DissolveDegenerate {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let distance = self.distance.max(0.0);
        let merged = without_short_edges(mesh, &selection, distance);
        let base = merged.as_ref().unwrap_or(mesh);
        let mut surface = Surface::new(base, distance);
        while surface.remove_some() {}
        if !surface.gone.is_empty() {
            return Ok(agreeing(surface.finish()));
        }
        let merged = merged.map(agreeing);
        merged.ok_or_else(|| OperationError::new("no edge or face is small enough"))
    }
}

/// Makes a single vertex of the ends of short edges. `None` if there are none.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
/// * `distance` - The longest edge that goes.
fn without_short_edges(mesh: &EditMesh, selection: &Selection, distance: f32) -> Option<EditMesh> {
    let edges = selection.elements(Domain::Edge);
    let ends = edges.map(|edge| mesh.edges()[edge as usize]);
    let short = ends.filter(|[a, b]| mesh.position(*a).distance(mesh.position(*b)) <= distance);
    let part = groups(mesh.count(Domain::Vertex), short);
    let parts = gather(part.into_iter().zip(0..)).into_iter();
    let parts = parts.map(|vertices| {
        let place = middle(mesh, &vertices);
        (vertices, place)
    });
    let parts: Vec<_> = parts.collect();
    (!parts.is_empty()).then(|| merge(mesh, &parts))
}

/// The faces of a mesh while the thin ones are removed.
struct Surface<'a> {
    mesh: &'a EditMesh,
    distance: f32,
    /// What is around each face. Nothing if it is gone.
    faces: Vec<Vec<(u32, Mix)>>,
    /// The ends of the edges that were the longest one of a face that is gone.
    gone: HashSet<[u32; 2]>,
    is_selected: Vec<bool>,
    /// The seams, the sharp and the creased edges, by their ends, each with the edge of the mesh
    /// that has its values.
    marked: HashMap<[u32; 2], u32>,
}

/// A face that is almost a line.
struct Thin {
    /// The ends of its longest side.
    ends: [u32; 2],
    /// The other vertices, from the second end to the first one, each with how far it is from the
    /// first end: 0 is there, and 1 is at the second one.
    others: Vec<(u32, f32)>,
}

impl<'a> Surface<'a> {
    /// Starts with all the faces.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `distance` - The width of the widest face that goes.
    fn new(mesh: &'a EditMesh, distance: f32) -> Self {
        let faces = mesh.faces().map(|face| {
            let corners = face.vertices().zip(face.indices().map(Mix::copy));
            corners.collect()
        });
        let marks = EdgeMarks::new(mesh);
        let marked = (0..)
            .zip(mesh.edges())
            .filter(|(edge, _)| marks.is_marked(*edge));
        Self {
            mesh,
            distance,
            marked: marked.map(|(edge, ends)| (sorted(*ends), edge)).collect(),
            faces: faces.collect(),
            gone: HashSet::new(),
            is_selected: Selection::of(mesh).faces,
        }
    }

    /// Removes thin faces. One that got more corners from another waits for the next time. Returns
    /// whether there was one.
    fn remove_some(&mut self) -> bool {
        let thin = (0..self.faces.len()).filter(|face| self.is_selected[*face]);
        let thin = thin.filter_map(|face| Some((face, self.thin(face)?)));
        let thin: Vec<_> = thin.collect();
        if thin.is_empty() {
            return false;
        }
        let around = self.around(&thin);
        let mut is_changed = vec![false; self.faces.len()];
        let mut is_found = false;
        for (face, thin) in thin {
            let ends = sorted(thin.ends);
            let mut beside = around[&ends].clone();
            beside.retain(|other| *other != face);
            let is_there = beside.iter().all(|other| !self.faces[*other].is_empty());
            if is_changed[face] || !is_there || self.gone.contains(&ends) {
                continue;
            }
            if self.is_same(face, &beside) {
                self.faces[beside[0]].clear();
            } else if self.fits(&thin, &beside) {
                for other in beside {
                    self.insert(&thin, other);
                    is_changed[other] = true;
                }
            } else {
                continue;
            }
            self.pass_marks(&thin);
            self.faces[face].clear();
            self.gone.insert(ends);
            is_found = true;
        }
        is_found
    }

    /// Whether the only face next to a thin one has the same vertices: nothing is left of both.
    ///
    /// # Arguments
    ///
    /// * `face` - The thin face.
    /// * `beside` - The faces next to it.
    fn is_same(&self, face: usize, beside: &[usize]) -> bool {
        let [other] = beside else { return false };
        let vertices = |face: usize| {
            let vertices = self.faces[face].iter().map(|(vertex, _)| *vertex);
            vertices.collect::<BTreeSet<_>>()
        };
        vertices(face) == vertices(*other)
    }

    /// Gives the marks of the longest side of a thin face to the others, which replace it.
    ///
    /// # Arguments
    ///
    /// * `thin` - The thin face.
    fn pass_marks(&mut self, thin: &Thin) {
        let Some(edge) = self.marked.get(&sorted(thin.ends)).copied() else {
            return;
        };
        let [first, last] = thin.ends;
        let others = thin.others.iter().map(|(vertex, _)| *vertex);
        let line: Vec<_> = [last].into_iter().chain(others).chain([first]).collect();
        for ends in line.windows(2) {
            self.marked
                .entry(sorted([ends[0], ends[1]]))
                .or_insert(edge);
        }
    }

    /// A face as a line, if it is thin enough.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    fn thin(&self, face: usize) -> Option<Thin> {
        let corners = &self.faces[face];
        let place = |side: usize| self.mesh.position(corners[side % corners.len()].0);
        let length = |side: &usize| place(*side).distance_squared(place(side + 1));
        let sides = 0..corners.len();
        let longest = sides.max_by(|a, b| length(a).total_cmp(&length(b)))?;
        let (start, along) = (place(longest), place(longest + 1) - place(longest));
        let along = along / along.length_squared().max(f32::MIN_POSITIVE);
        let others = (2..corners.len()).map(|side| {
            let part = (place(longest + side) - start).dot(along).clamp(0.0, 1.0);
            let on_line = start.lerp(place(longest + 1), part);
            let is_near = on_line.distance(place(longest + side)) <= self.distance;
            is_near.then_some((corners[(longest + side) % corners.len()].0, part))
        });
        Some(Thin {
            ends: [longest, longest + 1].map(|side| corners[side % corners.len()].0),
            others: others.collect::<Option<_>>()?,
        })
    }

    /// The faces that have the longest side of each thin one.
    ///
    /// # Arguments
    ///
    /// * `thin` - The thin faces.
    fn around(&self, thin: &[(usize, Thin)]) -> HashMap<[u32; 2], Vec<usize>> {
        let sides = thin.iter().map(|(_, thin)| (sorted(thin.ends), Vec::new()));
        let mut around: HashMap<_, Vec<_>> = sides.collect();
        for (face, corners) in self.faces.iter().enumerate() {
            let nexts = corners.iter().cycle().skip(1);
            for ((a, _), (b, _)) in corners.iter().zip(nexts) {
                around
                    .get_mut(&sorted([*a, *b]))
                    .into_iter()
                    .for_each(|faces| faces.push(face));
            }
        }
        around
    }

    /// Whether faces can go through the other vertices of a thin one without touching
    /// themselves.
    ///
    /// # Arguments
    ///
    /// * `thin` - The thin face.
    /// * `faces` - The faces next to it.
    fn fits(&self, thin: &Thin, faces: &[usize]) -> bool {
        let is_other = |vertex: u32| thin.others.iter().any(|(other, _)| *other == vertex);
        let mut corners = faces.iter().flat_map(|face| &self.faces[*face]);
        corners.all(|(vertex, _)| !is_other(*vertex))
    }

    /// Makes a face go through the other vertices of a thin one, instead of along its longest
    /// side.
    ///
    /// # Arguments
    ///
    /// * `thin` - The thin face.
    /// * `face` - The face, which has the longest side.
    fn insert(&mut self, thin: &Thin, face: usize) {
        let corners = &mut self.faces[face];
        let next = |side: usize| (side + 1) % corners.len();
        let is_side =
            |side: &usize| sorted([corners[*side].0, corners[next(*side)].0]) == sorted(thin.ends);
        let Some(side) = (0..corners.len()).find(is_side) else {
            return;
        };
        let turns_back = corners[side].0 == thin.ends[1];
        let [first, last] = [side, next(side)].map(|side| corners[side].1.clone());
        let new = thin.others.iter().map(|(vertex, part)| {
            let part = if turns_back { 1.0 - part } else { *part };
            let mix = Mix::blend([(first.clone(), 1.0 - part), (last.clone(), part)]);
            (*vertex, mix)
        });
        let mut new: Vec<_> = new.collect();
        if !turns_back {
            new.reverse();
        }
        corners.splice(side + 1..side + 1, new);
    }

    /// The mesh with the faces that are left.
    fn finish(self) -> EditMesh {
        let mut builder = MeshBuilder::new(self.mesh);
        for vertex in 0..self.mesh.count(Domain::Vertex) as u32 {
            builder.copy_vertex(vertex);
        }
        for (edge, ends) in (0..).zip(self.mesh.edges()) {
            let ends = sorted(*ends);
            if !self.gone.contains(&ends) {
                let from = *self.marked.get(&ends).unwrap_or(&edge);
                builder.edge(ends, Mix::copy(from));
            }
        }
        for (face, corners) in (0..).zip(self.faces) {
            builder.face(corners, Mix::copy(face));
        }
        builder.finish()
    }
}

/// The ends of an edge, the lowest one first.
///
/// # Arguments
///
/// * `ends` - The ends.
fn sorted(ends: [u32; 2]) -> [u32; 2] {
    let [a, b] = ends;
    [a.min(b), a.max(b)]
}
