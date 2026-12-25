//! Selects one element out of several, or the same on the other side.

use crate::common::{
    Elements, beside, membership, middle, selected, selected_faces, with_found, with_selection,
};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, NearPoints, Topology, names};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, active};
use modeling_types::{Operation, OperationError};
use std::collections::VecDeque;

/// Whether an element stays, in a line where gaps come again and again.
///
/// # Arguments
///
/// * `index` - Where the element is in the line.
/// * `kept` - How many elements there are before each gap, at least 1.
/// * `skipped` - How many elements there are in each gap.
/// * `offset` - How many elements to move the gaps by.
pub fn is_kept(index: u32, kept: u32, skipped: u32, offset: i32) -> bool {
    let kept = i64::from(kept.max(1));
    let place = i64::from(index) + i64::from(offset);
    place.rem_euclid(kept + i64::from(skipped)) < kept
}

/// Leaves out one element out of two in what is selected, or more, from the last one that was picked
/// to its neighbors.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.select_alternate")]
pub struct Alternate {
    /// The kind of the elements.
    pub what: Elements,
    /// How many steps to leave out, again and again.
    pub skipped: u32,
    /// How many steps stay selected before each gap.
    pub kept: u32,
    /// How many steps to move the gaps by.
    pub offset: i32,
}

impl Default for Alternate {
    fn default() -> Self {
        Self {
            what: Elements::default(),
            skipped: 1,
            kept: 1,
            offset: 0,
        }
    }
}

impl Operation for Alternate {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = selected(mesh)?;
        let domain = self.what.domain();
        let mut list = old.list(domain).to_vec();
        let first = active(mesh, domain).or_else(|| old.elements(domain).next());
        let first = first.ok_or_else(|| OperationError::new("nothing is selected"))?;
        let topology = Topology::new(mesh);
        let mut is_known = vec![false; list.len()];
        is_known[first as usize] = true;
        let mut waiting = VecDeque::from([(first, 0)]);
        while let Some((element, step)) = waiting.pop_front() {
            list[element as usize] = is_kept(step, self.kept, self.skipped, self.offset);
            for next in beside(mesh, &topology, self.what, element) {
                let is_new = old.list(domain)[next as usize] && !is_known[next as usize];
                if is_new {
                    is_known[next as usize] = true;
                    waiting.push_back((next, step + 1));
                }
            }
        }
        let selection = Selection::of_elements(mesh, domain, |it| list[it as usize]);
        Ok(with_selection(mesh.clone(), &selection))
    }
}

/// Selects a part of the elements at random, always the same ones for the same seed.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.select_random")]
pub struct SelectRandom {
    /// The kind of the elements.
    pub what: Elements,
    /// How many elements to take, from 0 for none to 1 for all of them.
    pub amount: f32,
    /// Another number takes other elements.
    pub seed: u32,
    /// Leaves these elements out of the selection instead of adding them.
    pub removes: bool,
}

impl Default for SelectRandom {
    fn default() -> Self {
        Self {
            what: Elements::default(),
            amount: 0.5,
            seed: 0,
            removes: false,
        }
    }
}

/// A number that looks random, always the same for the same element.
///
/// # Arguments
///
/// * `element` - The element.
/// * `seed` - Another one gives other numbers.
pub fn random(element: u32, seed: u32) -> u64 {
    let start = u64::from(seed) << 32 | u64::from(element);
    let mixed = start.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mixed = (mixed ^ mixed >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ mixed >> 31
}

impl Operation for SelectRandom {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let domain = self.what.domain();
        let hidden = mesh.values::<bool>(domain, names::HIDDEN);
        let is_shown = |it: &u32| !hidden.is_some_and(|hidden| hidden[*it as usize]);
        let all = 0..mesh.count(domain) as u32;
        let mut order: Vec<_> = all.clone().filter(is_shown).collect();
        order.sort_by_cached_key(|it| random(*it, self.seed));
        order.truncate((order.len() as f32 * self.amount.clamp(0.0, 1.0)).round() as usize);
        let taken = membership(all.len(), order);
        let is_taken = |it: u32| taken[it as usize];
        if !self.removes {
            return Ok(with_found(mesh, self.what, true, is_taken));
        }
        let old = Selection::of(mesh);
        let is_left = |it: u32| old.list(domain)[it as usize] && !is_taken(it);
        let selection = Selection::of_elements(mesh, domain, is_left);
        Ok(with_selection(mesh.clone(), &selection))
    }
}

/// Selects what is on the other side of the middle of the object, at the same place as in a mirror.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.select_mirrored")]
pub struct SelectMirrored {
    /// The kind of the elements.
    pub what: Elements,
    /// Looks on the other side of X.
    pub x: bool,
    /// Looks on the other side of Y.
    pub y: bool,
    /// Looks on the other side of Z.
    pub z: bool,
    /// Adds to what is selected.
    pub adds: bool,
}

impl Default for SelectMirrored {
    fn default() -> Self {
        Self {
            what: Elements::default(),
            x: true,
            y: false,
            z: false,
            adds: false,
        }
    }
}

/// How far from its exact place a mirrored element can be, as a part of the size of the mesh.
const MIRROR_REACH: f32 = 1e-4;

impl Operation for SelectMirrored {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = selected(mesh)?;
        let domain = self.what.domain();
        let places = || mesh.positions().iter().copied();
        let low = places().reduce(Vec3::min).unwrap_or_default();
        let high = places().reduce(Vec3::max).unwrap_or_default();
        let size = (high - low).max_element();
        let farthest = low.abs().max(high.abs()).max_element();
        let reach = (size * MIRROR_REACH).max(farthest * 4.0 * f32::EPSILON);
        let sides = [self.x, self.y, self.z].map(|is_on| if is_on { -1.0 } else { 1.0 });
        let sides = Vec3::from_array(sides);
        let place = |element: u32| middle(mesh, self.what, element);
        let mut known = NearPoints::new(reach);
        for element in old.elements(domain) {
            known.insert(place(element) * sides, element);
        }
        let is_mirrored = |element: u32| known.find(place(element)).is_some();
        Ok(with_found(mesh, self.what, self.adds, is_mirrored))
    }
}

/// Selects the faces around the selected ones, as long as the surface stays flat.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.select_flat")]
pub struct SelectFlat {
    /// How much a face can turn from the one before, in radians.
    pub angle: f32,
}

impl Default for SelectFlat {
    fn default() -> Self {
        Self {
            angle: 1.0_f32.to_radians(),
        }
    }
}

impl Operation for SelectFlat {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let topology = Topology::new(mesh);
        let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
        let mut found = selection.faces.clone();
        let mut waiting: Vec<_> = selection.elements(Domain::Face).collect();
        while let Some(face) = waiting.pop() {
            let normal = mesh.face_normal(face);
            for next in beside(mesh, &topology, Elements::Faces, face) {
                let is_out = hidden.is_some_and(|hidden| hidden[next as usize]);
                let is_flat = || normal.angle_between(mesh.face_normal(next)) <= self.angle;
                if !found[next as usize] && !is_out && is_flat() {
                    found[next as usize] = true;
                    waiting.push(next);
                }
            }
        }
        let is_found = |face: u32| found[face as usize];
        Ok(with_found(mesh, Elements::Faces, true, is_found))
    }
}
