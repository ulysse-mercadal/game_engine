//! Selects what is around something, or inside of it.

use crate::common::{
    Elements, groups, membership, region_border, selected, selected_faces, with_found,
};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use modeling_types::{Operation, OperationError};
use std::cmp::Reverse;
use std::collections::HashMap;

/// Selects the edges around the selected faces.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_border")]
pub struct SelectBorder;

impl Operation for SelectBorder {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let topology = Topology::new(mesh);
        let edges = mesh.count(Domain::Edge);
        let border = region_border(&topology, &selection.faces, edges).into_iter();
        let border = membership(edges, border.map(|corner| mesh.corner_edge(corner)));
        let is_found = |edge: u32| border[edge as usize];
        Ok(with_found(mesh, Elements::Edges, false, is_found))
    }
}

/// Selects the whole line of edges around each hole of the mesh, or around the mesh itself, that has
/// something selected.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_holes")]
pub struct SelectHoles {
    /// Adds to what is selected.
    pub adds: bool,
}

/// The next edge around a hole. `None` if the surface has no such edge.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - An edge that has only one face.
/// * `vertex` - The end of `edge` to turn around.
fn next_around_hole(mesh: &EditMesh, topology: &Topology, edge: u32, vertex: u32) -> Option<u32> {
    let mut corner = *topology.edge_corners(edge).first()?;
    for _ in 0..topology.vertex_corners(vertex).len() {
        let is_after = mesh.corner_vertex(corner) != vertex;
        let side = match is_after {
            true => topology.next(corner),
            false => topology.previous(corner),
        };
        let edge = mesh.corner_edge(side);
        corner = match topology.edge_corners(edge) {
            [_] => return Some(edge),
            [a, b] => *if *a == side { b } else { a },
            _ => return None,
        };
    }
    None
}

impl Operation for SelectHoles {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = selected(mesh)?;
        let topology = Topology::new(mesh);
        let edges = 0..mesh.count(Domain::Edge) as u32;
        let is_border = |edge: &u32| topology.edge_corners(*edge).len() == 1;
        let links = edges.clone().filter(is_border).flat_map(|edge| {
            let ends = mesh.edges()[edge as usize].into_iter();
            let next = ends.filter_map(|end| next_around_hole(mesh, &topology, edge, end));
            next.map(move |next| [edge, next]).collect::<Vec<_>>()
        });
        let holes = groups(edges.len(), links);
        let has_edges = old.edges.contains(&true);
        let is_start = |edge: &u32| match has_edges {
            true => old.edges[*edge as usize],
            false => {
                let mut ends = mesh.edges()[*edge as usize].into_iter();
                ends.any(|end| old.vertices[end as usize])
            }
        };
        let starts = edges.clone().filter(is_border).filter(is_start);
        let wanted = membership(edges.len(), starts.map(|edge| holes[edge as usize]));
        if !wanted.contains(&true) {
            return Err(OperationError::new("no selected edge is on a border"));
        }
        let is_found = |edge: u32| wanted[holes[edge as usize] as usize];
        Ok(with_found(mesh, Elements::Edges, self.adds, is_found))
    }
}

/// Selects the faces inside of closed lines of selected edges: the smaller side of each one.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_inside")]
pub struct SelectInside {
    /// Selects the larger side instead.
    pub larger: bool,
}

impl Operation for SelectInside {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = selected(mesh)?;
        let topology = Topology::new(mesh);
        let faces = mesh.count(Domain::Face);
        let edges = 0..mesh.count(Domain::Edge) as u32;
        let open = edges.filter(|edge| !old.edges[*edge as usize]);
        let links = open.flat_map(|edge| {
            let first = topology.edge_faces(edge).next();
            let others = topology.edge_faces(edge).skip(1);
            others.filter_map(move |other| Some([first?, other]))
        });
        let regions = groups(faces, links);
        let mut sizes = vec![0_usize; faces];
        for region in &regions {
            sizes[*region as usize] += 1;
        }
        let sides = |edge: u32| {
            let faces = topology.edge_faces(edge);
            let mut sides: Vec<_> = faces.map(|face| regions[face as usize]).collect();
            let count = sides.len();
            sides.sort_unstable();
            sides.dedup();
            (sides.len() == count && count > 0).then_some(sides)
        };
        let mut borders: Vec<_> = old.elements(Domain::Edge).filter_map(sides).collect();
        borders.sort_unstable();
        borders.dedup();
        let mut order: Vec<_> = borders.iter().flatten().copied().collect();
        order.sort_unstable();
        order.dedup();
        match self.larger {
            true => order.sort_by_key(|region| Reverse(sizes[*region as usize])),
            false => order.sort_by_key(|region| sizes[*region as usize]),
        }
        let mut around: HashMap<u32, Vec<usize>> = HashMap::new();
        for (index, sides) in borders.iter().enumerate() {
            for region in sides {
                around.entry(*region).or_default().push(index);
            }
        }
        let mut has_side = vec![false; borders.len()];
        let mut wanted = vec![false; faces];
        for region in order {
            for border in around.remove(&region).into_iter().flatten() {
                let is_new = !std::mem::replace(&mut has_side[border], true);
                wanted[region as usize] |= is_new;
            }
        }
        if !wanted.contains(&true) {
            return Err(OperationError::new(
                "the selected edges are not a closed line",
            ));
        }
        let is_found = |face: u32| wanted[regions[face as usize] as usize];
        Ok(with_found(mesh, Elements::Faces, false, is_found))
    }
}
