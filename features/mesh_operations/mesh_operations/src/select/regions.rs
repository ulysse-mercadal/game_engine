//! Selects the groups of faces that are put together like the selected ones.

use crate::common::{Elements, selected_faces, with_found};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use modeling_types::{Operation, OperationError};
use std::collections::HashMap;

/// Selects the parts of the mesh whose faces are put together like the selected ones, whatever their
/// size and their place.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_similar_regions")]
pub struct SelectSimilarRegions;

/// How to go from one face of a region to another, starting from the first one.
struct Step {
    /// The corner whose edge both faces share, in the face that is known.
    from: u32,
    /// The corner of the new face that has this edge.
    to: u32,
}

/// A group of selected faces that touch each other.
struct Region {
    /// A corner of the first face.
    first: u32,
    /// Every edge between two of the faces.
    steps: Vec<Step>,
}

impl Region {
    /// The regions of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `selected` - Whether each face is in one of them.
    fn all(mesh: &EditMesh, topology: &Topology, selected: &[bool]) -> Vec<Self> {
        let mut is_known = vec![false; selected.len()];
        let mut regions = Vec::new();
        for first in 0..selected.len() as u32 {
            if !selected[first as usize] || is_known[first as usize] {
                continue;
            }
            is_known[first as usize] = true;
            let mut faces = vec![first];
            let mut steps = Vec::new();
            let mut next = 0;
            while let Some(face) = faces.get(next).copied() {
                next += 1;
                let corners = mesh.face(face).indices();
                let links =
                    corners.filter_map(|from| Some([from, opposite(mesh, topology, from)?]));
                for [from, to] in links {
                    let other = topology.corner_face(to) as usize;
                    if !selected[other] {
                        continue;
                    }
                    steps.push(Step { from, to });
                    if !std::mem::replace(&mut is_known[other], true) {
                        faces.push(other as u32);
                    }
                }
            }
            regions.push(Self {
                first: mesh.face(first).indices().start,
                steps,
            });
        }
        regions
    }
}

/// The same edge in the face on its other side. `None` if there is not exactly one.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `corner` - The edge as a face has it.
fn opposite(mesh: &EditMesh, topology: &Topology, corner: u32) -> Option<u32> {
    match topology.edge_corners(mesh.corner_edge(corner)) {
        [a, b] => Some(if *a == corner { *b } else { *a }),
        _ => None,
    }
}

/// Where the faces of a region would be in another part of the mesh.
struct Match<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    /// Whether it goes around the faces the other way, as in a mirror.
    is_mirrored: bool,
    /// For each face of the region, one of its corners and the same one in the other part.
    corners: HashMap<u32, [u32; 2]>,
    /// The faces of the other part, with those that they are for.
    faces: HashMap<u32, u32>,
}

impl Match<'_> {
    /// The corner of the other part that goes with a corner of the region.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner of the region. Its face is known.
    fn other(&self, corner: u32) -> Option<u32> {
        let face = self.topology.corner_face(corner);
        let [known, other] = *self.corners.get(&face)?;
        let sides = self.mesh.face(face).len() as u32;
        let steps = (corner + sides - known) % sides;
        let other_face = self.topology.corner_face(other);
        let other_start = self.mesh.face(other_face).indices().start;
        let steps = if self.is_mirrored {
            sides - steps
        } else {
            steps
        };
        Some(other_start + (other - other_start + steps) % sides)
    }

    /// Puts two faces together. Returns whether it is possible.
    ///
    /// # Arguments
    ///
    /// * `corner` - A corner of a face of the region.
    /// * `other` - The one that goes with it.
    fn link(&mut self, corner: u32, other: u32) -> bool {
        let [face, other_face] = [corner, other].map(|it| self.topology.corner_face(it));
        if self.corners.contains_key(&face) {
            return self.other(corner) == Some(other);
        }
        if self.mesh.face(face).len() != self.mesh.face(other_face).len()
            || self.faces.insert(other_face, face).is_some()
        {
            return false;
        }
        self.corners.insert(face, [corner, other]);
        true
    }

    /// Goes through a whole region. Returns whether the other part is the same.
    ///
    /// # Arguments
    ///
    /// * `region` - The region.
    /// * `start` - The corner that goes with its first one.
    /// * `is_free` - Tells whether a face can be used.
    fn fits(&mut self, region: &Region, start: u32, is_free: impl Fn(u32) -> bool) -> bool {
        self.link(region.first, start)
            && region.steps.iter().all(|step| {
                let other = self.other(step.from);
                let other = other.and_then(|it| opposite(self.mesh, self.topology, it));
                other.is_some_and(|other| {
                    is_free(self.topology.corner_face(other)) && self.link(step.to, other)
                })
            })
    }
}

impl Operation for SelectSimilarRegions {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let topology = Topology::new(mesh);
        let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
        let is_shown = |face: u32| !hidden.is_some_and(|hidden| hidden[face as usize]);
        let mut found = selection.faces.clone();
        for region in Region::all(mesh, &topology, &selection.faces) {
            for start in 0..mesh.count(Domain::Corner) as u32 {
                let is_free = |face: u32| !found[face as usize] && is_shown(face);
                if !is_free(topology.corner_face(start)) {
                    continue;
                }
                let part = [false, true].into_iter().find_map(|is_mirrored| {
                    let mut part = Match {
                        mesh,
                        topology: &topology,
                        is_mirrored,
                        corners: HashMap::new(),
                        faces: HashMap::new(),
                    };
                    part.fits(&region, start, is_free).then_some(part.faces)
                });
                for face in part.into_iter().flatten() {
                    found[face.0 as usize] = true;
                }
            }
        }
        let is_found = |face: u32| found[face as usize];
        Ok(with_found(mesh, Elements::Faces, true, is_found))
    }
}
