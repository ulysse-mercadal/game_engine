//! The elements that the user picked one by one. The last one is the active one: some tools treat it
//! differently from the rest of the selection.

use edit_mesh_types::{Domain, EditMesh, names};

/// Notes that the user picked these elements, after those that they picked before.
///
/// # Arguments
///
/// * `mesh` - The mesh to change.
/// * `domain` - The kind of the elements.
/// * `elements` - The elements, in order. They are selected already.
///
/// # Panics
///
/// Panics if the mesh does not have one of the elements.
pub fn pick(mesh: &mut EditMesh, domain: Domain, elements: &[u32]) {
    if elements.is_empty() {
        return;
    }
    let order = mesh.values_mut::<i32>(domain, names::PICKED);
    let last = order.iter().copied().max().unwrap_or(0);
    for (rank, element) in (last + 1..).zip(elements) {
        order[*element as usize] = rank;
    }
}

/// The selected elements that the user picked, from the first one to the last one. If something
/// made several elements from one of them, none of these was picked.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of the elements.
pub fn picks(mesh: &EditMesh, domain: Domain) -> Vec<u32> {
    let order = mesh.values::<i32>(domain, names::PICKED);
    let selected = mesh.values::<bool>(domain, names::SELECTED);
    let ranks = order.unwrap_or_default().iter();
    let ranks = ranks.zip(selected.unwrap_or_default()).zip(0..);
    let picked = ranks.filter(|((rank, is_selected), _)| **rank > 0 && **is_selected);
    let mut picked: Vec<_> = picked.map(|((rank, _), it)| (*rank, it)).collect();
    picked.sort_unstable();
    let alone = picked.chunk_by(|a, b| a.0 == b.0);
    let alone = alone.filter(|same| same.len() == 1).flatten();
    alone.map(|(_, element)| *element).collect()
}

/// The last selected element that the user picked.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of the element.
pub fn active(mesh: &EditMesh, domain: Domain) -> Option<u32> {
    picks(mesh, domain).pop()
}

/// Forgets the picked elements that are not selected anymore.
///
/// # Arguments
///
/// * `mesh` - The mesh to change.
/// * `domain` - The kind of the elements.
/// * `selected` - Whether each one is selected.
pub(crate) fn forget_picks(mesh: &mut EditMesh, domain: Domain, selected: &[bool]) {
    let Some(order) = mesh.values::<i32>(domain, names::PICKED) else {
        return;
    };
    let ranks = || order.iter().zip(selected);
    if !ranks().any(|(rank, is_selected)| *rank != 0 && *is_selected) {
        mesh.remove_values(domain, names::PICKED);
    } else if ranks().any(|(rank, is_selected)| *rank != 0 && !is_selected) {
        let order = mesh.values_mut::<i32>(domain, names::PICKED).iter_mut();
        let gone = order
            .zip(selected)
            .filter(|(_, is_selected)| !**is_selected);
        gone.for_each(|(rank, _)| *rank = 0);
    }
}
