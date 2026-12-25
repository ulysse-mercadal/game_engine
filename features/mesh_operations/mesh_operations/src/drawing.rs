//! Lines drawn on a mesh, that cut its faces.

use crate::common::with_selection;
use crate::patchwork::{Around, Patchwork};
use crate::slice::{Lines, slice};
use edit_mesh_types::{EditMesh, Mix, NearPoints, Topology};
use glam::Vec3;
use mesh_tools_types::{FlatFace, Selection};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Two points closer than this part of the size of the mesh are the same one.
const NEAR: f32 = 1e-6;

/// Lines on the faces of a mesh, from one point to another.
pub struct Drawing<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    /// How far from each other two points are the same.
    near: f32,
    patchwork: Patchwork<'a>,
    /// Where the vertices are, the new ones at the end.
    places: Vec<Vec3>,
    /// The new vertices of each edge, with where they are on it, from 0 to 1.
    on_edges: BTreeMap<u32, Vec<(f32, u32)>>,
    /// The new vertices inside of each face.
    in_faces: BTreeMap<u32, NearPoints>,
    lines: BTreeMap<u32, Lines>,
}

/// A mesh once it was cut along a drawing.
pub struct Drawn {
    /// The mesh. The vertices that it had keep their numbers.
    pub mesh: EditMesh,
    /// The ends of the lines, the lowest one first.
    pub lines: BTreeSet<[u32; 2]>,
}

impl<'a> Drawing<'a> {
    /// Starts without a line.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh to draw on.
    /// * `topology` - The topology of `mesh`.
    pub fn new(mesh: &'a EditMesh, topology: &'a Topology) -> Self {
        let places = mesh.positions().to_vec();
        let farthest = places.iter().map(|place| place.abs().max_element());
        Self {
            mesh,
            topology,
            near: farthest.fold(0.0, f32::max).max(1e-3) * NEAR,
            patchwork: Patchwork::new(mesh),
            places,
            on_edges: BTreeMap::new(),
            in_faces: BTreeMap::new(),
            lines: BTreeMap::new(),
        }
    }

    /// How far from each other two points are the same.
    pub fn near(&self) -> f32 {
        self.near
    }

    /// Where a vertex is, one of the mesh or a new one.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn place(&self, vertex: u32) -> Vec3 {
        self.places[vertex as usize]
    }

    /// The vertex at a point of an edge. It is a new one if there is none there.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    /// * `part` - Where the point is on it, from 0 to 1.
    pub fn on_edge(&mut self, edge: u32, part: f32) -> u32 {
        let ends = self.mesh.edges()[edge as usize];
        let [a, b] = ends.map(|end| self.mesh.position(end));
        let place = a.lerp(b, part);
        let known = self.on_edges.entry(edge).or_default();
        let known = known.iter().map(|(_, vertex)| *vertex);
        let mut known = ends.into_iter().chain(known);
        let is_there = |vertex: &u32| self.places[*vertex as usize].distance(place) <= self.near;
        if let Some(vertex) = known.find(is_there) {
            return vertex;
        }
        self.new_on_edge(edge, part)
    }

    /// A new vertex at a point of an edge, even if there is one there.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    /// * `part` - Where the point is on it, from 0 to 1.
    pub fn new_on_edge(&mut self, edge: u32, part: f32) -> u32 {
        let [a, b] = self.mesh.edges()[edge as usize];
        let place = self.mesh.position(a).lerp(self.mesh.position(b), part);
        let vertex = self.add(place, Mix::between(a, b, part));
        self.on_edges.entry(edge).or_default().push((part, vertex));
        vertex
    }

    /// The vertex at a point of a face, or of its border. It is a new one if there is none there.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `place` - Where the point is.
    pub fn on_face(&mut self, face: u32, place: Vec3) -> u32 {
        let corners = self.mesh.face(face);
        let sides = corners.edges().map(|edge| {
            let [a, b] = self.mesh.edges()[edge as usize].map(|end| self.mesh.position(end));
            let length = a.distance_squared(b).max(f32::MIN_POSITIVE);
            let part = ((place - a).dot(b - a) / length).clamp(0.0, 1.0);
            (a.lerp(b, part).distance(place), edge, part)
        });
        let closest = sides.min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, edge, part)) = closest.filter(|(away, ..)| *away <= self.near * 2.0) {
            return self.on_edge(edge, part);
        }
        let near = self.near;
        let known = self.in_faces.entry(face);
        let known = known.or_insert_with(|| NearPoints::new(near));
        if let Some(vertex) = known.find(place) {
            return vertex;
        }
        let vertices: Vec<_> = self.mesh.face(face).vertices().collect();
        let flat = self.flat(vertices.iter().copied());
        let weights = flat.weights(flat.flatten(place));
        let vertex = self.add(place, Mix::weighted(vertices.into_iter().zip(weights)));
        let known = self.in_faces.get_mut(&face);
        known
            .into_iter()
            .for_each(|known| known.insert(place, vertex));
        vertex
    }

    /// Draws a line on a face. Nothing is drawn along its border or outside.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `ends` - Two vertices of the face, or new ones on it.
    pub fn line(&mut self, face: u32, ends: [u32; 2]) {
        let flat = self.flat(self.mesh.face(face).vertices());
        let [a, b] = ends.map(|end| flat.flatten(self.places[end as usize]));
        let middle = a.midpoint(b);
        if flat.contains(middle) && flat.to_border(middle) > self.near {
            self.lines.entry(face).or_default().add(ends);
        }
    }

    /// Cuts the mesh. Lines that stop inside of a face are left out.
    pub fn finish(mut self) -> Drawn {
        let mut faces: BTreeSet<_> = self.lines.keys().copied().collect();
        faces.iter().for_each(|face| self.cross(*face));
        let on_edges = std::mem::take(&mut self.on_edges);
        let mut is_used = HashSet::new();
        let mut sides: BTreeMap<u32, Vec<(f32, u32)>> = BTreeMap::new();
        for (edge, mut points) in on_edges
            .into_iter()
            .filter(|(_, points)| !points.is_empty())
        {
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
            let [first, last] = self.mesh.edges()[edge as usize];
            let vertices = points.iter().map(|(_, vertex)| *vertex);
            is_used.extend(vertices.clone());
            let line: Vec<_> = [first].into_iter().chain(vertices).chain([last]).collect();
            self.patchwork.remove_edge([first, last]);
            for ends in line.windows(2) {
                self.patchwork.edge([ends[0], ends[1]], Mix::copy(edge));
            }
            faces.extend(self.topology.edge_faces(edge));
            sides.insert(edge, points);
        }
        let mut drawn = BTreeSet::new();
        for face in faces {
            let around = self.around(face, &sides);
            let lines = self.lines.remove(&face).unwrap_or_default();
            let ends: Vec<_> = lines.edges().collect();
            let flat = self.flat(around.iter().map(|(vertex, _)| *vertex));
            let place = |vertex: u32| flat.flatten(self.places[vertex as usize]);
            let parts = slice(&flat, around, lines, place);
            let vertices = parts.iter().flatten().map(|(vertex, _)| *vertex);
            is_used.extend(vertices);
            drawn.extend(ends);
            self.patchwork.replace(face, parts);
        }
        for vertex in self.mesh.positions().len() as u32..self.places.len() as u32 {
            if !is_used.contains(&vertex) {
                self.patchwork.remove_vertex(vertex);
            }
        }
        let (mesh, numbers) = self.patchwork.finish_with_numbers();
        let lines = drawn.into_iter().filter_map(|[a, b]| {
            let [a, b] = [numbers[a as usize]?, numbers[b as usize]?];
            Some([a.min(b), a.max(b)])
        });
        Drawn {
            lines: lines.collect(),
            mesh,
        }
    }

    /// Cuts the lines of a face where they meet each other.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    fn cross(&mut self, face: u32) {
        let lines = self.lines.remove(&face).unwrap_or_default();
        let flat = self.flat(self.mesh.face(face).vertices());
        let mut edges: Vec<_> = lines.edges().collect();
        let place = |vertex: u32| self.places[vertex as usize];
        let low = |ends: &[u32; 2]| place(ends[0]).x.min(place(ends[1]).x);
        let high = |ends: &[u32; 2]| place(ends[0]).x.max(place(ends[1]).x);
        edges.sort_by(|a, b| low(a).total_cmp(&low(b)));
        let mut cuts: Vec<Vec<Vec3>> = vec![Vec::new(); edges.len()];
        for (index, one) in edges.iter().enumerate() {
            let end = high(one) + self.near;
            let nexts = index + 1..edges.len();
            for other in nexts.take_while(|next| low(&edges[*next]) <= end) {
                let lines = [*one, edges[other]].map(|ends| ends.map(place));
                let [on_one, on_other] = meetings(&flat, lines, self.near);
                cuts[index].extend(on_one);
                cuts[other].extend(on_other);
            }
        }
        let mut lines = Lines::default();
        for (ends, cuts) in edges.into_iter().zip(cuts) {
            let mut vertices = ends.to_vec();
            vertices.extend(cuts.into_iter().map(|place| self.on_face(face, place)));
            let start = self.places[ends[0] as usize];
            let distance = |vertex: &u32| self.places[*vertex as usize].distance(start);
            vertices.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
            vertices.dedup();
            vertices
                .windows(2)
                .for_each(|ends| lines.add([ends[0], ends[1]]));
        }
        self.lines.insert(face, lines);
    }

    /// Adds a vertex.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is.
    /// * `from` - The vertices of the mesh that it is made from.
    fn add(&mut self, place: Vec3, from: Mix) -> u32 {
        self.places.push(place);
        self.patchwork.vertex(place, from)
    }

    /// A face as it is seen from its front.
    ///
    /// # Arguments
    ///
    /// * `vertices` - The vertices around it.
    fn flat(&self, vertices: impl Iterator<Item = u32>) -> FlatFace {
        let points = vertices.map(|vertex| self.places[vertex as usize]);
        FlatFace::new(&points.collect::<Vec<_>>())
    }

    /// The corners of a face, with the new ones on its sides.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `sides` - The new vertices of each edge, in order, with where they are on it.
    fn around(&self, face: u32, sides: &BTreeMap<u32, Vec<(f32, u32)>>) -> Around {
        let corners = self.mesh.face(face);
        let mut around = Around::new();
        for ((vertex, corner), edge) in
            (corners.vertices().zip(corners.indices())).zip(corners.edges())
        {
            around.push((vertex, Mix::copy(corner)));
            let points = sides.get(&edge).into_iter().flatten().copied();
            let next = self.topology.next(corner);
            let is_forwards = self.mesh.edges()[edge as usize][0] == vertex;
            let point = |(part, vertex): (f32, u32)| {
                let part = if is_forwards { part } else { 1.0 - part };
                (vertex, Mix::between(corner, next, part))
            };
            match is_forwards {
                true => around.extend(points.map(point)),
                false => around.extend(points.rev().map(point)),
            }
        }
        around
    }
}

impl Drawn {
    /// The mesh with the lines selected, and nothing else.
    pub fn with_lines(self) -> EditMesh {
        let ends = self.mesh.edges().iter();
        let is_line: Vec<_> = ends
            .map(|[a, b]| self.lines.contains(&[*a.min(b), *a.max(b)]))
            .collect();
        let selection = Selection::of_edges(&self.mesh, |edge| is_line[edge as usize]);
        with_selection(self.mesh, &selection)
    }
}

/// Where each of two lines of a face has to be cut for them to only meet at their ends.
///
/// # Arguments
///
/// * `flat` - The face.
/// * `lines` - The ends of both lines.
/// * `near` - How far from each other two points are the same.
fn meetings(flat: &FlatFace, lines: [[Vec3; 2]; 2], near: f32) -> [Vec<Vec3>; 2] {
    let ends_on = |line: [Vec3; 2], other: [Vec3; 2]| -> Vec<Vec3> {
        let [a, b] = line;
        let length = a.distance_squared(b).max(f32::MIN_POSITIVE);
        let is_inside = |place: &Vec3| {
            let along = ((place - a).dot(b - a) / length).clamp(0.0, 1.0);
            let is_end = place.distance(a) <= near || place.distance(b) <= near;
            !is_end && a.lerp(b, along).distance(*place) <= near
        };
        other.into_iter().filter(is_inside).collect()
    };
    let found = [ends_on(lines[0], lines[1]), ends_on(lines[1], lines[0])];
    if found.iter().any(|places| !places.is_empty()) {
        return found;
    }
    let [[a, b], [c, d]] = lines.map(|line| line.map(|end| flat.flatten(end)));
    let [from, to] = [(b - a).perp_dot(c - a), (b - a).perp_dot(d - a)];
    let [first, last] = [(d - c).perp_dot(a - c), (d - c).perp_dot(b - c)];
    let crosses = from * to < 0.0 && first * last < 0.0;
    let place = lines[0][0].lerp(lines[0][1], first / (first - last));
    let mut ends = lines.as_flattened().iter();
    match crosses && ends.all(|end| end.distance(place) > near) {
        true => [vec![place], vec![place]],
        false => found,
    }
}
