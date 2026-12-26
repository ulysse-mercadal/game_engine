//! Selects the groups of faces that are put together like the selected ones.

use crate::common::{Elements, selected_faces, with_found};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use modeling_types::{Operation, OperationError};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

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
    faces: Vec<u32>,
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
        let mut left = selected.to_vec();
        let mut regions = Vec::new();
        for first in 0..left.len() as u32 {
            if left[first as usize] {
                regions.push(Self::around(mesh, topology, first, selected, &mut left));
            }
        }
        regions
    }

    /// The region that has a face.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `first` - The face.
    /// * `selected` - Whether each face is in a region.
    /// * `left` - The same, without the faces of the regions that are known. Those of this one are
    ///   taken out.
    fn around(
        mesh: &EditMesh,
        topology: &Topology,
        first: u32,
        selected: &[bool],
        left: &mut [bool],
    ) -> Self {
        left[first as usize] = false;
        let mut faces = vec![first];
        let mut index = 0;
        let mut steps = Vec::new();
        while let Some(face) = faces.get(index).copied() {
            index += 1;
            for from in mesh.face(face).indices() {
                let to = opposite(mesh, topology, from);
                let is_inside = |to: &u32| selected[topology.corner_face(*to) as usize];
                let Some(to) = to.filter(is_inside) else {
                    continue;
                };
                steps.push(Step { from, to });
                let other = topology.corner_face(to);
                if std::mem::replace(&mut left[other as usize], false) {
                    faces.push(other);
                }
            }
        }
        Self {
            first: mesh.face(first).indices().start,
            faces,
            steps,
        }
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

/// How many faces are compared before giving up, for large selections in very regular meshes.
const LONGEST_SEARCH: u32 = 20_000_000;

/// Looks for the same regions in a mesh.
struct Search<'a> {
    mesh: &'a EditMesh,
    topology: Topology,
    /// How many faces can still be compared.
    left: Cell<u32>,
}

impl Search<'_> {
    /// The faces that are put together like a region, from one of them.
    ///
    /// # Arguments
    ///
    /// * `region` - The region.
    /// * `start` - The corner that goes with its first one.
    /// * `is_free` - Tells whether a face can be used.
    fn part(&self, region: &Region, start: u32, is_free: impl Fn(u32) -> bool) -> Option<Vec<u32>> {
        [false, true].into_iter().find_map(|is_mirrored| {
            let mut part = Match {
                mesh: self.mesh,
                topology: &self.topology,
                is_mirrored,
                corners: HashMap::new(),
                faces: HashMap::new(),
            };
            let fits = part.fits(region, start, &is_free);
            let compared = part.faces.len() as u32 + 1;
            self.left.set(self.left.get().saturating_sub(compared));
            fits.then(|| part.faces.into_keys().collect())
        })
    }

    /// Whether two regions are the same.
    ///
    /// # Arguments
    ///
    /// * `region` - One of them.
    /// * `other` - The other one.
    fn are_same(&self, region: &Region, other: &Region) -> bool {
        let counts = |region: &Region| (region.faces.len(), region.steps.len());
        if counts(region) != counts(other) {
            return false;
        }
        let faces: HashSet<_> = other.faces.iter().copied().collect();
        let mut starts = other
            .faces
            .iter()
            .flat_map(|face| self.mesh.face(*face).indices());
        starts.any(|start| {
            self.left.get() > 0
                && self
                    .part(region, start, |face| faces.contains(&face))
                    .is_some()
        })
    }
}

impl Operation for SelectSimilarRegions {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let search = Search {
            mesh,
            topology: Topology::new(mesh),
            left: Cell::new(LONGEST_SEARCH),
        };
        let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
        let is_shown = |face: u32| !hidden.is_some_and(|hidden| hidden[face as usize]);
        let mut found = selection.faces.clone();
        let mut known: Vec<Region> = Vec::new();
        for region in Region::all(mesh, &search.topology, &selection.faces) {
            if !known.iter().any(|known| search.are_same(known, &region)) {
                known.push(region);
            }
        }
        for region in known {
            for start in 0..mesh.count(Domain::Corner) as u32 {
                let is_free = |face: u32| !found[face as usize] && is_shown(face);
                if !is_free(search.topology.corner_face(start)) {
                    continue;
                }
                if search.left.get() == 0 {
                    return Err(OperationError::new(
                        "the selected faces are too many to look for the same ones",
                    ));
                }
                for face in search.part(&region, start, is_free).into_iter().flatten() {
                    found[face as usize] = true;
                }
            }
        }
        let is_found = |face: u32| found[face as usize];
        Ok(with_found(mesh, Elements::Faces, true, is_found))
    }
}
