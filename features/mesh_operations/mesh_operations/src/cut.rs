use crate::common::{membership, selected, with_selection};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, edge_ring, random_direction, random_part, thickness_directions};
use modeling_types::{Gesture, Operation, OperationError};
use std::collections::{HashMap, HashSet};

pub(crate) const MAX_CUTS: u32 = 500;

/// How close to the ends of an edge a line that follows another one can be, as a part of the edge.
const CLOSEST: f32 = 0.001;

/// Cuts the selected edges, and the faces between them, which can become round.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.subdivide")]
pub struct Subdivide {
    /// How many times each edge is cut.
    pub cuts: u32,
    /// How much the new vertices follow a round surface that goes through the old ones: 0 for the flat faces as
    /// they were, 1 for about a ball from a cube. Faces with more than four sides only follow at their border.
    pub smoothness: f32,
    /// How far the new vertices go at random, 1 for about the distance between them.
    pub noise: f32,
    /// From 0, where they go in any direction, to 1, where they go up or down from the surface.
    pub along_normals: f32,
    /// Another one gives other directions.
    pub seed: u32,
}

impl Default for Subdivide {
    fn default() -> Self {
        Self {
            cuts: 1,
            smoothness: 0.0,
            noise: 0.0,
            along_normals: 0.0,
            seed: 0,
        }
    }
}

impl Operation for Subdivide {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        if !selection.edges.contains(&true) {
            return Err(OperationError::new("no edge is selected"));
        }
        let cuts = self.cuts.clamp(1, MAX_CUTS);
        let part = |_, cut: u32| (cut + 1) as f32 / (cuts + 1) as f32;
        let cut = cut_and_shape(mesh, &selection.edges, cuts, part, |builder| {
            if self.smoothness != 0.0 {
                make_round(builder, self.smoothness);
            }
            if self.noise != 0.0 {
                self.add_noise(builder, cuts);
            }
        })?;
        let edges = [cut.pieces, cut.lines].concat();
        let edges = membership(cut.mesh.count(Domain::Edge), edges);
        let selection = Selection::of_edges(&cut.mesh, |edge| edges[edge as usize]);
        Ok(with_selection(cut.mesh, &selection))
    }
}

impl Subdivide {
    /// Moves the new vertices of a mesh at random.
    ///
    /// # Arguments
    ///
    /// * `builder` - The mesh, which starts with the vertices of its source.
    /// * `cuts` - How many times each edge was cut.
    fn add_noise(&self, builder: &mut MeshBuilder, cuts: u32) {
        let mesh = builder.source();
        let normals = thickness_directions(mesh, &Topology::new(mesh), |_| true);
        let seeds = [0, 1, 2].map(|index| self.seed.wrapping_mul(3).wrapping_add(index));
        let along_normals = self.along_normals.clamp(0.0, 1.0);
        for vertex in mesh.count(Domain::Vertex)..builder.vertex_count() {
            let vertex = vertex as u32;
            let source = builder.vertex_source(vertex);
            let normal = source.sum(|old| normals[old].normalize_or_zero());
            let height = random_part(vertex, seeds[2]) * 2.0 - 1.0;
            let any = random_direction(vertex, [seeds[0], seeds[1]]) * height;
            let way = any.lerp(normal.normalize_or_zero() * height, along_normals);
            let ends = source.parts().map(|(end, _)| mesh.position(end));
            let ends: Vec<_> = ends.collect();
            let sizes = ends.iter().map(|end| end.distance(ends[0]));
            let size = sizes.fold(0.0, f32::max) / (cuts + 1) as f32;
            let place = builder.position(vertex);
            builder.set_position(vertex, place + way * size * self.noise);
        }
    }
}

/// Adds lines of edges around the mesh, across faces with four sides.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.loop_cut")]
pub struct LoopCut {
    /// The edge that is cut first. The line goes through the faces next to it.
    pub edge: u32,
    /// How many lines there are.
    pub cuts: u32,
    /// From -1 to 1: how close the lines are to one end of the edges or to the other.
    pub slide: f32,
    /// Keeps the same distance to the loop beside the line everywhere, to follow its shape. Only for a single line.
    pub is_even: bool,
    /// This distance is to the loop on the other side.
    pub flips: bool,
    /// How much the lines follow a round surface, as the one of a subdivision: 0 for flat faces.
    pub smoothness: f32,
}

impl Default for LoopCut {
    fn default() -> Self {
        Self {
            edge: 0,
            cuts: 1,
            slide: 0.0,
            is_even: false,
            flips: false,
            smoothness: 0.0,
        }
    }
}

impl Operation for LoopCut {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        let cuts = self.cuts.saturating_add_signed(gesture.scrolled);
        let cuts = cuts.clamp(1, MAX_CUTS);
        let ends = mesh.edges().get(self.edge as usize);
        let slide = ends.map_or(0.0, |ends| {
            let [a, b] = ends.map(|end| mesh.position(end));
            gesture.share_of(b - a) * (cuts + 1) as f32
        });
        Self {
            cuts,
            slide: gesture.typed.unwrap_or(slide).clamp(-1.0, 1.0),
            ..self.clone()
        }
    }

    /// All the lines slide together, and the first one never goes past the end of the
    /// edges.
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if self.edge as usize >= mesh.count(Domain::Edge) {
            return Err(OperationError::new("the edge to cut is not there anymore"));
        }
        let cuts = self.cuts.clamp(1, MAX_CUTS);
        let ring = edge_ring(mesh, &Topology::new(mesh), self.edge);
        let is_flipped: HashMap<_, _> = ring.into_iter().collect();
        let edges = membership(mesh.count(Domain::Edge), is_flipped.keys().copied());
        let room = 1.0 / (cuts + 1) as f32;
        let slide = self.slide.clamp(-1.0, 1.0) * room;
        let length = |edge: u32| {
            let [a, b] = mesh.edges()[edge as usize].map(|end| mesh.position(end));
            a.distance(b).max(f32::MIN_POSITIVE)
        };
        let first = length(self.edge);
        let along = |edge, cut: u32| {
            let part = (cut + 1) as f32 * room + slide;
            let followed = match (self.is_even && cuts == 1, self.flips) {
                (false, _) => return part,
                (true, false) => part * first / length(edge),
                (true, true) => 1.0 - (1.0 - part) * first / length(edge),
            };
            followed.clamp(CLOSEST, 1.0 - CLOSEST)
        };
        let part = |edge, cut: u32| match is_flipped[&edge] {
            true => 1.0 - along(edge, cuts - 1 - cut),
            false => along(edge, cut),
        };
        let cut = cut_and_shape(mesh, &edges, cuts, part, |builder| {
            if self.smoothness != 0.0 {
                make_round(builder, self.smoothness);
            }
        })?;
        let lines = membership(cut.mesh.count(Domain::Edge), cut.lines);
        let selection = Selection::of_edges(&cut.mesh, |edge| lines[edge as usize]);
        Ok(with_selection(cut.mesh, &selection))
    }
}

/// Moves the new vertices of a mesh towards a round surface. Each one goes to the middle of the planes that touch
/// the surface at the old vertices that it comes from, so faces that are side by side stay together. Edges
/// without a face stay straight.
///
/// # Arguments
///
/// * `builder` - The mesh, which starts with the vertices of its source.
/// * `smoothness` - How far they go. 1 for all the way.
fn make_round(builder: &mut MeshBuilder, smoothness: f32) {
    let mesh = builder.source();
    let topology = Topology::new(mesh);
    let is_wire = |(edge, _): &(u32, _)| topology.edge_corners(*edge).is_empty();
    let wires = (0..).zip(mesh.edges()).filter(is_wire);
    let wires: HashSet<_> = wires.flat_map(|(_, [a, b])| [[*a, *b], [*b, *a]]).collect();
    let normals = thickness_directions(mesh, &topology, |_| true);
    let normals = normals.into_iter().map(Vec3::normalize_or_zero);
    let normals: Vec<_> = normals.collect();
    for vertex in mesh.count(Domain::Vertex)..builder.vertex_count() {
        let vertex = vertex as u32;
        let place = builder.position(vertex);
        let source = builder.vertex_source(vertex);
        let ends: Vec<_> = source.parts().map(|(end, _)| end).collect();
        if <[u32; 2]>::try_from(ends).is_ok_and(|ends| wires.contains(&ends)) {
            continue;
        }
        let moved = source.sum(|old| {
            let normal = normals[old];
            normal * (mesh.position(old as u32) - place).dot(normal)
        });
        builder.set_position(vertex, place + moved * smoothness);
    }
}

pub(crate) struct Cut {
    pub mesh: EditMesh,
    /// What the edges that were cut became.
    pub pieces: Vec<u32>,
    /// The new edges across faces.
    pub lines: Vec<u32>,
}

/// Cuts some edges several times.
///
/// Faces with four sides get lines across when two opposite sides are cut, and a grid
/// when all of them are. Triangles that are cut all around get smaller triangles. The
/// others only get the new vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `edges` - Whether to cut each edge.
/// * `cuts` - How many times to cut each of them.
/// * `part` - Gives where each cut is on an edge, from 0 to 1.
///
/// # Errors
///
/// Fails if the mesh would be too large.
pub(crate) fn cut_edges(
    mesh: &EditMesh,
    edges: &[bool],
    cuts: u32,
    part: impl Fn(u32, u32) -> f32,
) -> Result<Cut, OperationError> {
    cut_and_shape(mesh, edges, cuts, part, |_| {})
}

/// The same as [`cut_edges`], and moves the new vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `edges` - Whether to cut each edge.
/// * `cuts` - How many times to cut each of them.
/// * `part` - Gives where each cut is on an edge, from 0 to 1.
/// * `shape` - Moves them. The first vertices are those of the mesh.
///
/// # Errors
///
/// Fails if the mesh would be too large.
fn cut_and_shape(
    mesh: &EditMesh,
    edges: &[bool],
    cuts: u32,
    part: impl Fn(u32, u32) -> f32,
    shape: impl FnOnce(&mut MeshBuilder),
) -> Result<Cut, OperationError> {
    if size_once_cut(mesh, edges, cuts as usize) > LARGEST {
        return Err(OperationError::too_large());
    }
    let topology = Topology::new(mesh);
    let mut builder = MeshBuilder::new(mesh);
    for vertex in 0..mesh.count(Domain::Vertex) as u32 {
        builder.copy_vertex(vertex);
    }
    let CutLines {
        lines,
        parts,
        pieces,
    } = cut_lines(mesh, &mut builder, edges, cuts, part);
    let mut cutter = Cutter {
        mesh,
        topology: &topology,
        builder,
        lines: &lines,
        parts: &parts,
        new: Vec::new(),
        cuts: cuts as usize,
    };
    for (index, face) in (0..).zip(mesh.faces()) {
        let is_cut = face.edges().map(|edge| edges[edge as usize]);
        match is_cut.collect::<Vec<_>>()[..] {
            [true, true, true, true] => cutter.grid(index, 0, cutter.cuts),
            [true, false, true, false] => cutter.grid(index, 0, 0),
            [false, true, false, true] => cutter.grid(index, 1, 0),
            [true, true, true] => cutter.triangle(index),
            _ => cutter.polygon(index),
        }
    }
    shape(&mut cutter.builder);
    Ok(Cut {
        lines: cutter.new,
        mesh: cutter.builder.finish(),
        pieces,
    })
}

/// The edges of a mesh once some are cut.
struct CutLines {
    /// The vertices of each edge, from one end to the other.
    lines: Vec<Vec<u32>>,
    /// Where each of these vertices is on the edge, from 0 to 1.
    parts: Vec<Vec<f32>>,
    /// The new edges that the cut ones became.
    pieces: Vec<u32>,
}

/// Adds the edges of a mesh to a new one, in several pieces for those that are cut.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `builder` - The new mesh, which already has the vertices.
/// * `edges` - Whether to cut each edge.
/// * `cuts` - How many times to cut each of them.
/// * `part` - Gives where each cut is on an edge, from 0 to 1.
fn cut_lines(
    mesh: &EditMesh,
    builder: &mut MeshBuilder,
    edges: &[bool],
    cuts: u32,
    part: impl Fn(u32, u32) -> f32,
) -> CutLines {
    let mut pieces = Vec::new();
    let mut lines: Vec<Vec<u32>> = Vec::with_capacity(edges.len());
    let mut parts: Vec<Vec<f32>> = Vec::with_capacity(edges.len());
    for (edge, [a, b]) in (0..).zip(mesh.edges()) {
        let mut line = vec![*a];
        let mut on_line = vec![0.0];
        if edges[edge as usize] {
            for cut in 0..cuts {
                let part = part(edge, cut);
                let place = mesh.position(*a).lerp(mesh.position(*b), part);
                line.push(builder.vertex(place, Mix::between(*a, *b, part)));
                on_line.push(part);
            }
        }
        line.push(*b);
        on_line.push(1.0);
        for ends in line.windows(2) {
            let piece = builder.edge([ends[0], ends[1]], Mix::copy(edge));
            pieces.extend(piece.filter(|_| edges[edge as usize]));
        }
        lines.push(line);
        parts.push(on_line);
    }
    CutLines {
        lines,
        parts,
        pieces,
    }
}

/// About how many edges or faces there will be, whichever are more.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `edges` - Whether each edge is cut.
/// * `cuts` - How many times each of them is cut.
fn size_once_cut(mesh: &EditMesh, edges: &[bool], cuts: usize) -> usize {
    let faces = mesh.faces().map(|face| {
        let cut = face.edges().filter(|edge| edges[*edge as usize]);
        match cut.count() {
            0 => 1,
            1 | 2 => cuts + 1,
            _ => (cuts + 1) * (cuts + 1),
        }
    });
    let edges = edges.iter().filter(|is_cut| **is_cut).count() * cuts;
    faces.sum::<usize>().max(edges)
}

struct Cutter<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    builder: MeshBuilder<'a>,
    /// The vertices of each edge with those that are added, from its first end to the other.
    lines: &'a [Vec<u32>],
    /// Where each of them is on its edge, from 0 to 1.
    parts: &'a [Vec<f32>],
    /// Edges across faces.
    new: Vec<u32>,
    cuts: usize,
}

impl Cutter<'_> {
    /// The vertices of the side that starts at a corner, with where they are from it.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn side(&self, corner: u32) -> Vec<(u32, f32)> {
        let edge = self.mesh.corner_edge(corner) as usize;
        let line = self.lines[edge].iter().copied();
        let line = line.zip(self.parts[edge].iter().copied());
        match self.lines[edge][0] == self.mesh.corner_vertex(corner) {
            true => line.collect(),
            false => line
                .rev()
                .map(|(vertex, part)| (vertex, 1.0 - part))
                .collect(),
        }
    }

    /// Adds a face again, with the new vertices of its sides.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    fn polygon(&mut self, face: u32) {
        let mut corners = Vec::new();
        for corner in self.mesh.face(face).indices() {
            let next = self.topology.next(corner);
            let mut side = self.side(corner);
            side.pop();
            let side = side.into_iter();
            corners.extend(side.map(|(vertex, part)| (vertex, Mix::between(corner, next, part))));
        }
        self.builder.face(corners, Mix::copy(face));
    }

    /// Cuts a face with four sides by lines from one side to the opposite one, and by
    /// others across them.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `first` - The side, from 0 to 3, where the lines start.
    /// * `rows` - How many lines go across them.
    fn grid(&mut self, face: u32, first: u32, rows: usize) {
        let columns = self.grid_points(face, first, rows);
        let last = columns.len() - 1;
        for (index, pair) in columns.windows(2).enumerate() {
            let [left, right] = pair else { continue };
            for row in 0..=rows {
                let corners = [&left[row], &right[row], &right[row + 1], &left[row + 1]];
                self.builder
                    .face(corners.map(Clone::clone), Mix::copy(face));
                if index + 1 < last {
                    self.add_line(right[row].0, right[row + 1].0);
                }
                if row < rows {
                    self.add_line(left[row + 1].0, right[row + 1].0);
                }
            }
        }
    }

    /// The vertices of the grid that a face is cut into, column by column. Those inside the face
    /// are made.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `first` - The side, from 0 to 3, where the columns start.
    /// * `rows` - How many lines go across them.
    fn grid_points(&mut self, face: u32, first: u32, rows: usize) -> Vec<Vec<(u32, Mix)>> {
        let start = self.mesh.face(face).indices().start;
        let corners = [0, 1, 2, 3].map(|side| start + (first + side) % 4);
        let near = self.side(corners[0]);
        let mut far = self.side(corners[2]);
        far.reverse();
        let mut left = self.side(corners[3]);
        left.reverse();
        let right = self.side(corners[1]);
        let last = near.len() - 1;
        let columns = near
            .iter()
            .zip(&far)
            .enumerate()
            .map(|(column, (near, far))| {
                let points = (0..=rows + 1).map(|row| {
                    let along = match (row, column) {
                        (0, _) => 0.0,
                        (row, _) if row == rows + 1 => 1.0,
                        (row, 0) => 1.0 - left[row].1,
                        (row, column) if column == last => right[row].1,
                        (row, _) => row as f32 / (rows + 1) as f32,
                    };
                    let across = near.1 + ((1.0 - far.1) - near.1) * along;
                    let mix = |[a, b, c, d]: [u32; 4]| {
                        Mix::weighted([
                            (a, (1.0 - across) * (1.0 - along)),
                            (b, across * (1.0 - along)),
                            (c, across * along),
                            (d, (1.0 - across) * along),
                        ])
                    };
                    let vertex = match (row, column) {
                        (0, _) => near.0,
                        (row, _) if row == rows + 1 => far.0,
                        (row, 0) => left[row].0,
                        (row, column) if column == last => right[row].0,
                        _ => {
                            let vertices = corners.map(|corner| self.mesh.corner_vertex(corner));
                            let [a, b] = [near.0, far.0].map(|it| self.builder.position(it));
                            self.builder.vertex(a.lerp(b, along), mix(vertices))
                        }
                    };
                    (vertex, mix(corners))
                });
                points.collect::<Vec<_>>()
            });
        columns.collect()
    }

    /// Cuts a triangle in smaller ones. They are between lines that start from its last
    /// side and get shorter and shorter.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    fn triangle(&mut self, face: u32) {
        let start = self.mesh.face(face).indices().start;
        let corners = [start, start + 1, start + 2];
        let sides = corners.map(|corner| self.side(corner));
        let count = self.cuts + 1;
        let rows = (0..=count).map(|row| {
            let points = (0..=count - row).map(|column| {
                let [b, c] = [column, row].map(|step| step as f32 / count as f32);
                let mix = |[x, y, z]: [u32; 3]| Mix::weighted([(x, 1.0 - b - c), (y, b), (z, c)]);
                let vertices = corners.map(|corner| self.mesh.corner_vertex(corner));
                let vertex = match (row, column) {
                    (0, _) => sides[0][column].0,
                    (_, 0) => sides[2][count - row].0,
                    _ if row + column == count => sides[1][row].0,
                    _ => {
                        let mix = mix(vertices);
                        let place = mix.sum(|vertex| self.mesh.position(vertex as u32));
                        self.builder.vertex(place, mix)
                    }
                };
                (vertex, mix(corners))
            });
            points.collect::<Vec<_>>()
        });
        let rows: Vec<_> = rows.collect();
        for pair in rows.windows(2) {
            let [near, far] = pair else { continue };
            for column in 0..far.len() {
                let corners = [&near[column], &near[column + 1], &far[column]];
                self.builder
                    .face(corners.map(Clone::clone), Mix::copy(face));
                self.add_line(near[column + 1].0, far[column].0);
                if column + 1 < far.len() {
                    let corners = [&near[column + 1], &far[column + 1], &far[column]];
                    self.builder
                        .face(corners.map(Clone::clone), Mix::copy(face));
                    self.add_line(far[column].0, far[column + 1].0);
                }
            }
        }
    }

    /// Adds an edge that was not in the mesh before.
    ///
    /// # Arguments
    ///
    /// * `a` - The vertex at one end.
    /// * `b` - The vertex at the other end.
    fn add_line(&mut self, a: u32, b: u32) {
        self.new.extend(self.builder.edge([a, b], Mix::nothing()));
    }
}
