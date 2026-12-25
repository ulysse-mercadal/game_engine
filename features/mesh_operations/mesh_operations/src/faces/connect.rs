use crate::common::{agreeing, selected};
use crate::patchwork::{Around, Patchwork};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Mix, Topology};
use engine_api::ecs::Component;
use modeling_types::{Operation, OperationError};
use std::collections::HashSet;

/// Cuts the faces that have several selected vertices, from each one to the next one around the
/// face.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.connect_pairs")]
pub struct ConnectPairs;

impl Operation for ConnectPairs {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let mut patchwork = Patchwork::new(mesh);
        let mut is_changed = false;
        for face in 0..mesh.count(Domain::Face) as u32 {
            let around = patchwork.around(face);
            let sides =
                (0..around.len()).filter(|side| selection.vertices[around[*side].0 as usize]);
            let parts = cut_between(&around, &sides.collect::<Vec<_>>());
            if parts.len() > 1 {
                patchwork.replace(face, parts);
                is_changed = true;
            }
        }
        match is_changed {
            true => Ok(agreeing(patchwork.finish())),
            false => Err(OperationError::new("no face has two vertices to connect")),
        }
    }
}

/// Cuts a face from each corner of a list to the next one.
///
/// # Arguments
///
/// * `around` - The corners of the face.
/// * `sides` - The positions of the corners to connect, in order.
fn cut_between(around: &Around, sides: &[usize]) -> Vec<Around> {
    if sides.len() < 2 {
        return vec![around.clone()];
    }
    let mut parts = Vec::new();
    let nexts = sides.iter().cycle().skip(1);
    for (start, end) in sides.iter().zip(nexts) {
        let length = (end + around.len() - start) % around.len() + 1;
        let part = around.iter().cycle().skip(*start).take(length);
        parts.push(part.cloned().collect::<Around>());
    }
    parts.push(sides.iter().map(|side| around[*side].clone()).collect());
    parts.retain(|part| part.len() > 2);
    parts
}

/// Cuts the selected faces along the selected edges that are inside of them: lines that go from a
/// corner to another one, and have no face yet.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.split_by_edges")]
pub struct SplitByEdges;

impl Operation for SplitByEdges {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let is_line =
            |edge: &u32| selection.edges[*edge as usize] && topology.edge_corners(*edge).is_empty();
        let mut patchwork = Patchwork::new(mesh);
        let mut used = HashSet::new();
        let mut is_changed = false;
        for face in selection.elements(Domain::Face) {
            let mut parts = vec![patchwork.around(face)];
            while let Some((part, line)) = line_inside(mesh, &topology, &parts, &used, &is_line) {
                used.extend(line.edges);
                let around = parts.swap_remove(part);
                parts.extend(cut_along(&around, &line.vertices));
            }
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

/// Edges that follow each other.
struct Line {
    edges: Vec<u32>,
    vertices: Vec<u32>,
}

/// Finds a line of edges that goes from a corner of a face to another one, with the position of this
/// face in a list.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `parts` - The faces.
/// * `used` - The edges that already cut a face.
/// * `is_line` - Tells whether an edge can cut faces.
fn line_inside(
    mesh: &EditMesh,
    topology: &Topology,
    parts: &[Around],
    used: &HashSet<u32>,
    is_line: &impl Fn(&u32) -> bool,
) -> Option<(usize, Line)> {
    parts.iter().enumerate().find_map(|(part, around)| {
        let ends: HashSet<_> = around.iter().map(|(vertex, _)| *vertex).collect();
        let starts = around.iter().map(|(vertex, _)| *vertex);
        let line = starts.flat_map(|start| {
            let edges = topology.vertex_edges(start).iter().copied();
            let edges = edges.filter(|edge| is_line(edge) && !used.contains(edge));
            edges.map(move |edge| (start, edge))
        });
        let mut lines = line.filter_map(|(start, edge)| {
            follow(mesh, topology, start, edge, &ends, &|edge| {
                is_line(edge) && !used.contains(edge)
            })
        });
        lines.next().map(|line| (part, line))
    })
}

/// Follows a line of edges to a corner of a face. `None` if it stops before, comes back, or has
/// several ways to go.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `start` - Where it starts.
/// * `edge` - The first edge.
/// * `ends` - The corners of the face.
/// * `is_line` - Tells whether an edge can be in the line.
fn follow(
    mesh: &EditMesh,
    topology: &Topology,
    start: u32,
    edge: u32,
    ends: &HashSet<u32>,
    is_line: &impl Fn(&u32) -> bool,
) -> Option<Line> {
    let mut line = Line {
        edges: vec![edge],
        vertices: vec![start],
    };
    loop {
        let (vertex, edge) = (*line.vertices.last()?, *line.edges.last()?);
        let [a, b] = mesh.edges()[edge as usize];
        let next = if a == vertex { b } else { a };
        if line.vertices.contains(&next) {
            return None;
        }
        line.vertices.push(next);
        if ends.contains(&next) {
            return Some(line);
        }
        let others = topology.vertex_edges(next).iter().copied();
        let mut others = others.filter(|other| *other != edge && is_line(other));
        match (others.next(), others.next()) {
            (Some(next), None) => line.edges.push(next),
            _ => return None,
        }
    }
}

/// Cuts a face in two along a line. The vertices inside of the line get the mix of both ends.
///
/// # Arguments
///
/// * `around` - The corners of the face.
/// * `line` - The vertices of the line. The first one and the last one are corners of the face.
fn cut_along(around: &Around, line: &[u32]) -> [Around; 2] {
    let position = |vertex: u32| around.iter().position(|(other, _)| *other == vertex);
    let last = line.len() - 1;
    let [start, end] = [line[0], line[last]].map(|end| position(end).unwrap_or(0));
    let inside = (1..last).map(|index| {
        let part = index as f32 / last as f32;
        let ends = [
            (around[start].1.clone(), 1.0 - part),
            (around[end].1.clone(), part),
        ];
        (line[index], Mix::blend(ends))
    });
    let inside: Vec<_> = inside.collect();
    let side = |from: usize, to: usize| {
        let length = (to + around.len() - from) % around.len() + 1;
        let side = around.iter().cycle().skip(from).take(length);
        side.cloned().collect::<Around>()
    };
    let mut first = side(start, end);
    first.extend(inside.iter().rev().cloned());
    let mut second = side(end, start);
    second.extend(inside);
    [first, second]
}
