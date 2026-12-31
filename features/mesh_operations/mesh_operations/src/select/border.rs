//! Selects what is around something, or inside of it.

use crate::clean::next_around_hole;
use crate::common::{Elements, membership, region_border, selected, selected_faces, with_found};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use mesh_tools_types::groups;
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

/// The edges of some lines, without those that lead nowhere: one end of such an edge has no other edge, or only ones that lead
/// nowhere too.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edges` - Whether each edge is in a line.
fn without_open_ends(mesh: &EditMesh, topology: &Topology, edges: &[bool]) -> Vec<bool> {
    let mut left = edges.to_vec();
    let is_left = |edge: &&u32| edges[**edge as usize];
    let vertices = 0..mesh.count(Domain::Vertex) as u32;
    let uses = vertices.map(|vertex| topology.vertex_edges(vertex).iter().filter(is_left).count());
    let mut uses: Vec<_> = uses.collect();
    let open = (0..).zip(&uses).filter(|(_, uses)| **uses == 1);
    let mut open: Vec<u32> = open.map(|(vertex, _)| vertex).collect();
    while let Some(vertex) = open.pop() {
        let mut edges = topology.vertex_edges(vertex).iter();
        let Some(edge) = edges.find(|edge| left[**edge as usize]) else {
            continue;
        };
        left[*edge as usize] = false;
        for end in mesh.edges()[*edge as usize] {
            uses[end as usize] -= 1;
            if uses[end as usize] == 1 {
                open.push(end);
            }
        }
    }
    left
}

/// Selects the faces inside of closed lines of selected edges: the smaller side of each one.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_inside")]
pub struct SelectInside {
    /// Selects the larger side instead.
    pub larger: bool,
}

impl SelectInside {
    /// Tells which regions have a better one on the other side of a line. The border of the mesh does not
    /// make them wanted then.
    ///
    /// # Arguments
    ///
    /// * `borders` - The regions on the sides of each line.
    /// * `sizes` - How many faces each region has.
    fn other_sides(&self, borders: &[Vec<u32>], sizes: &[usize]) -> Vec<bool> {
        let mut is_other = vec![false; sizes.len()];
        for sides in borders {
            let sizes_around = sides.iter().map(|region| sizes[*region as usize]);
            let best = match self.larger {
                true => sizes_around.max(),
                false => sizes_around.min(),
            };
            for region in sides {
                is_other[*region as usize] |= Some(sizes[*region as usize]) != best;
            }
        }
        is_other
    }
}

impl Operation for SelectInside {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let old = selected(mesh)?;
        let topology = Topology::new(mesh);
        let faces = mesh.count(Domain::Face);
        let edges = 0..mesh.count(Domain::Edge) as u32;
        let open = edges.filter(|edge| !old.edges[*edge as usize]);
        let links = open.clone().flat_map(|edge| {
            let first = topology.edge_faces(edge).next();
            let others = topology.edge_faces(edge).skip(1);
            others.filter_map(move |other| Some([first?, other]))
        });
        let regions = groups(faces, links);
        let mut sizes = vec![0_usize; faces];
        for region in &regions {
            sizes[*region as usize] += 1;
        }
        let mut is_open = vec![false; faces];
        for edge in open.filter(|edge| topology.edge_corners(*edge).len() == 1) {
            let face = topology.edge_faces(edge).next();
            face.into_iter()
                .for_each(|face| is_open[regions[face as usize] as usize] = true);
        }
        let closed = without_open_ends(mesh, &topology, &old.edges);
        let sides = |edge: u32| {
            let faces = topology.edge_faces(edge);
            let mut sides: Vec<_> = faces.map(|face| regions[face as usize]).collect();
            let count = sides.len();
            sides.sort_unstable();
            sides.dedup();
            let is_line = count > 1 || (count == 1 && closed[edge as usize]);
            (sides.len() == count && is_line).then_some(sides)
        };
        let mut borders: Vec<_> = old.elements(Domain::Edge).filter_map(sides).collect();
        borders.sort_unstable();
        borders.dedup();
        let is_other = self.other_sides(&borders, &sizes);
        borders.retain(|sides| sides.len() > 1 || !is_other[sides[0] as usize]);
        let mut order: Vec<_> = borders.iter().flatten().copied().collect();
        order.sort_unstable();
        order.dedup();
        match self.larger {
            true => order.sort_by_key(|it| (Reverse(sizes[*it as usize]), is_open[*it as usize])),
            false => order.sort_by_key(|it| (sizes[*it as usize], is_open[*it as usize])),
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
