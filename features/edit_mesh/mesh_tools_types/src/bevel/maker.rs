use super::dome::Dome;
use super::plan::Plan;
use super::{BevelTarget, Beveled, curve};
use crate::FlatFace;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};
use glam::{Vec2, Vec3};
use std::collections::HashMap;

/// A vertex of the new mesh next to a cut one, with what it takes from the corner of its face.
#[derive(Clone, Debug)]
struct Point {
    vertex: u32,
    mix: Mix,
}

/// The new vertices from one side of a cut to the other, both included.
type Arc = Vec<u32>;

pub(super) struct Maker<'a> {
    pub plan: &'a Plan<'a>,
    pub builder: MeshBuilder<'a>,
    /// Vertices that stay.
    kept: Vec<u32>,
    /// For each corner, the vertices that replace it, in the order of the face.
    points: Vec<Vec<Point>>,
    arcs: HashMap<[u32; 2], Arc>,
    /// The last face that got a point inside, since its corners follow each other.
    flat: Option<(u32, FlatFace)>,
    pub segments: usize,
}

impl<'a> Maker<'a> {
    /// Starts without any vertex.
    ///
    /// # Arguments
    ///
    /// * `plan` - What to cut and by how much.
    pub fn new(plan: &'a Plan<'a>) -> Self {
        Self {
            plan,
            builder: MeshBuilder::new(plan.mesh),
            kept: Vec::new(),
            points: Vec::new(),
            arcs: HashMap::new(),
            flat: None,
            segments: plan.bevel.segments.max(1) as usize,
        }
    }

    /// Makes the new mesh. The faces that replace edges and vertices come after the
    /// others.
    pub fn make(mut self) -> Beveled {
        self.add_vertices();
        self.add_edges();
        self.add_faces();
        let first_new_face = self.builder.face_count() as u32;
        for edge in 0..self.plan.edges.len() as u32 {
            if self.plan.edges[edge as usize] > 0.0 {
                self.cut_edge(edge);
            }
        }
        for vertex in 0..self.plan.is_cut.len() as u32 {
            if self.plan.is_cut[vertex as usize] {
                self.close(vertex);
            }
        }
        Beveled {
            mesh: self.builder.finish(),
            first_new_face,
        }
    }

    /// Adds the vertices that stay, then those that replace the corners of faces. A
    /// vertex that is cut is not copied here, unless it has no face: its edges still
    /// need it.
    fn add_vertices(&mut self) {
        let plan = self.plan;
        for vertex in 0..plan.is_cut.len() as u32 {
            let has_wire = |edge: &u32| plan.topology.edge_corners(*edge).is_empty();
            let edges = plan.topology.vertex_edges(vertex);
            let is_kept = !plan.is_cut[vertex as usize] || edges.iter().all(has_wire);
            let kept = is_kept.then(|| self.builder.copy_vertex(vertex));
            self.kept.push(kept.unwrap_or(u32::MAX));
        }
        let mut slid = HashMap::new();
        for corner in 0..plan.mesh.count(Domain::Corner) as u32 {
            let points = self.points_of(corner, &mut slid);
            self.points.push(points);
        }
    }

    /// Adds the vertices that replace a corner of a face. There are two when neither of
    /// its sides is cut and its vertex is, one otherwise.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner of the old mesh.
    /// * `slid` - The vertices that were already added on edges that stay, by old vertex and edge, for both faces to use the same.
    fn points_of(&mut self, corner: u32, slid: &mut HashMap<(u32, u32), u32>) -> Vec<Point> {
        let plan = self.plan;
        let vertex = plan.mesh.corner_vertex(corner);
        if !plan.is_cut[vertex as usize] {
            let mix = Mix::copy(corner);
            let vertex = self.kept[vertex as usize];
            return vec![Point { vertex, mix }];
        }
        let edges = plan.sides(corner);
        let others = [plan.topology.previous(corner), plan.topology.next(corner)];
        let moved = plan.moved(corner);
        let moved = [moved.before, moved.after];
        let at = plan.mesh.position(vertex);
        let is_edge_cut = edges.map(|edge| plan.edges[edge as usize] > 0.0);
        let part = |side: usize| {
            let length = plan.length(edges[side]);
            match length > f32::EPSILON {
                true => moved[side] * plan.scale / length,
                false => 0.0,
            }
        };
        let end = |side: usize| plan.mesh.corner_vertex(others[side]);
        if is_edge_cut == [true, true] && plan.is_straight(corner) {
            let place = at + plan.moved_inside(corner) * plan.scale;
            let new = self.builder.vertex(place, Mix::copy(vertex));
            let mix = self.mix_inside(corner, place);
            return vec![Point { vertex: new, mix }];
        }
        if is_edge_cut == [true, true] {
            let parts = [part(0), part(1)];
            let toward = |side: usize| (plan.mesh.position(end(side)) - at) * parts[side];
            let rest = 1.0 - parts[0] - parts[1];
            let mix = |own, others: [u32; 2]| {
                Mix::weighted([(own, rest), (others[0], parts[0]), (others[1], parts[1])])
            };
            let place = at + toward(0) + toward(1);
            let new = self.builder.vertex(place, mix(vertex, [end(0), end(1)]));
            let mix = mix(corner, others);
            return vec![Point { vertex: new, mix }];
        }
        let sides = (0..2).filter(|side| !is_edge_cut[*side]);
        let points = sides.map(|side| {
            let part = part(side);
            let aside = plan.aside(edges[side], vertex) * plan.scale;
            let place = at.lerp(plan.mesh.position(end(side)), part) + aside;
            let new = *slid.entry((vertex, edges[side])).or_insert_with(|| {
                self.builder
                    .vertex(place, Mix::between(vertex, end(side), part))
            });
            let is_inside = is_edge_cut.contains(&true) && plan.is_straight(corner);
            let mix = match is_inside && aside != Vec3::ZERO {
                true => self.mix_inside(corner, place),
                false => Mix::between(corner, others[side], part),
            };
            Point { vertex: new, mix }
        });
        points.collect()
    }

    /// What a point in the face of a corner is made from. Only three corners of the face count, or a face with many of them
    /// would take ages.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    /// * `place` - Where the point is.
    fn mix_inside(&mut self, corner: u32, place: Vec3) -> Mix {
        let mesh = self.plan.mesh;
        let index = self.plan.topology.corner_face(corner);
        let face = mesh.face(index);
        let known = self.flat.take().filter(|(known, _)| *known == index);
        let (_, flat) = self.flat.insert(known.unwrap_or_else(|| {
            let points: Vec<_> = face.vertices().map(|it| mesh.position(it)).collect();
            (index, FlatFace::new(&points))
        }));
        match flat.shares(flat.flatten(place)) {
            Some(shares) => {
                let first = face.indices().start;
                Mix::weighted(shares.map(|(corner, share)| (first + corner as u32, share)))
            }
            None => Mix::copy(corner),
        }
    }

    fn add_edges(&mut self) {
        let mesh = self.plan.mesh;
        for (edge, ends) in (0..).zip(mesh.edges()) {
            let mix = Mix::copy(edge);
            match self.plan.topology.edge_corners(edge).first() {
                Some(corner) => {
                    let next = self.plan.topology.next(*corner);
                    let ends = [
                        self.points[*corner as usize].last(),
                        self.points[next as usize].first(),
                    ];
                    let ends = ends.map(|point| point.expect("each corner has one").vertex);
                    if self.plan.edges[edge as usize] == 0.0 {
                        self.builder.edge(ends, mix);
                    }
                }
                None => {
                    let ends = ends.map(|end| match self.kept[end as usize] {
                        u32::MAX => {
                            self.kept[end as usize] = self.builder.copy_vertex(end);
                            self.kept[end as usize]
                        }
                        kept => kept,
                    });
                    self.builder.edge(ends, mix);
                }
            }
        }
    }

    fn add_faces(&mut self) {
        for (index, face) in (0..).zip(self.plan.mesh.faces()) {
            let mut corners = Vec::new();
            for corner in face.indices() {
                let points = self.points[corner as usize].clone();
                let is_rounded = self.plan.bevel.target == BevelTarget::Vertices;
                if let ([first, last], true) = (&points[..], is_rounded) {
                    let at = self
                        .plan
                        .mesh
                        .position(self.plan.mesh.corner_vertex(corner));
                    let arc = self.arc([first.vertex, last.vertex], at);
                    let count = (arc.len() - 1) as f32;
                    corners.extend(arc.into_iter().enumerate().map(|(step, vertex)| {
                        let part = step as f32 / count;
                        let mixes = [(first.mix.clone(), 1.0 - part), (last.mix.clone(), part)];
                        (vertex, Mix::blend(mixes))
                    }));
                } else {
                    corners.extend(points.into_iter().map(|point| (point.vertex, point.mix)));
                }
            }
            self.builder.face(corners, Mix::copy(index));
        }
    }

    /// The vertices from one point to another, on a curve that goes towards a corner.
    /// Both ends are included, and the same curve is only made once.
    ///
    /// # Arguments
    ///
    /// * `start` - The new vertex where it starts.
    /// * `end` - The new vertex where it ends.
    /// * `corner` - Where the curve goes towards.
    fn arc(&mut self, [start, end]: [u32; 2], corner: Vec3) -> Arc {
        if start == end {
            return vec![start; self.segments + 1];
        }
        let key = [start.min(end), start.max(end)];
        if !self.arcs.contains_key(&key) {
            let [a, b] = key.map(|vertex| self.builder.position(vertex));
            let mut arc = vec![key[0]];
            for step in 1..self.segments {
                let part = step as f32 / self.segments as f32;
                let place = curve(a, b, corner, part, self.plan.bevel.profile);
                let mix = self.vertex_mix(key, part);
                arc.push(self.builder.vertex(place, mix));
            }
            arc.push(key[1]);
            self.arcs.insert(key, arc);
        }
        let mut arc = self.arcs[&key].clone();
        if arc[0] != start {
            arc.reverse();
        }
        arc
    }

    /// Weights and other values of vertices change little on such a distance, so those between
    /// two others take the ones of the closest.
    ///
    /// # Arguments
    ///
    /// * `start` - The new vertex at one end.
    /// * `end` - The new vertex at the other end.
    /// * `part` - How far from the start it is, from 0 to 1.
    fn vertex_mix(&self, [start, end]: [u32; 2], part: f32) -> Mix {
        let closest = if part < 0.5 { start } else { end };
        self.builder.vertex_source(closest).clone()
    }

    /// The arc from the first face of an edge to the other one, at one of its ends.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge of the old mesh.
    /// * `points` - The new vertices on the first face and on the other one.
    /// * `vertex` - The vertex of the old mesh at this end.
    fn edge_side(&mut self, edge: u32, points: [u32; 2], vertex: u32) -> Side {
        let ends = self.plan.mesh.edges()[edge as usize];
        let [a, b] = ends.map(|end| self.plan.mesh.position(end));
        let along = (b - a).normalize_or_zero();
        let at = self.plan.mesh.position(vertex);
        let middle = points.map(|point| (self.builder.position(point) - at).dot(along));
        let corner = at + along * (middle[0] + middle[1]) / 2.0;
        Side {
            arc: self.arc(points, corner),
            corner: Some(corner),
        }
    }

    /// The point of a corner that is on the side of an edge.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner of the old mesh.
    /// * `is_after` - Whether the edge is the one that leaves the corner, not the one that comes to it.
    fn point(&self, corner: u32, is_after: bool) -> &Point {
        let points = &self.points[corner as usize];
        let point = if is_after {
            points.last()
        } else {
            points.first()
        };
        point.expect("each corner has one")
    }

    /// Adds the faces that replace an edge. The left face goes along it from `start` to
    /// `end`, and the right one back. Where both sides have different texture
    /// coordinates, each new face takes those of one side: it cannot go from one part
    /// of a texture to another.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge of the old mesh.
    fn cut_edge(&mut self, edge: u32) {
        let topology = &self.plan.topology;
        let &[left, right] = topology.edge_corners(edge) else {
            return;
        };
        let faces = [left, right].map(|corner| topology.corner_face(corner));
        let (left_end, right_end) = (topology.next(left), topology.next(right));
        let mesh = self.plan.mesh;
        let (start, end) = (mesh.corner_vertex(left), mesh.corner_vertex(right));
        let start_points = [self.point(left, true), self.point(right_end, false)].map(Point::clone);
        let end_points = [self.point(left_end, false), self.point(right, true)].map(Point::clone);
        let start_arc = self
            .edge_side(edge, [0, 1].map(|it| start_points[it].vertex), start)
            .arc;
        let end_arc = self
            .edge_side(edge, [0, 1].map(|it| end_points[it].vertex), end)
            .arc;
        let is_split = is_split(mesh, [left, right_end], [left_end, right]);
        for step in 0..self.segments {
            let is_left = step * 2 < self.segments;
            let face = faces[usize::from(!is_left)];
            let mix = |[left, right]: &[Point; 2], step: usize| {
                let part = match is_split {
                    true => f32::from(!is_left),
                    false => step as f32 / self.segments as f32,
                };
                Mix::blend([(left.mix.clone(), 1.0 - part), (right.mix.clone(), part)])
            };
            let corners = [
                (end_arc[step], mix(&end_points, step)),
                (start_arc[step], mix(&start_points, step)),
                (start_arc[step + 1], mix(&start_points, step + 1)),
                (end_arc[step + 1], mix(&end_points, step + 1)),
            ];
            self.builder.face(corners, Mix::copy(face));
        }
    }

    /// Adds the faces that replace a vertex, once for each fan of faces around it.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex of the old mesh.
    fn close(&mut self, vertex: u32) {
        let mut waiting = self.plan.topology.vertex_corners(vertex).to_vec();
        while let Some(corner) = waiting.last().copied() {
            let fan = self.fan(corner);
            waiting.retain(|other| *other != corner && !fan.contains(other));
            self.close_fan(vertex, &fan);
        }
    }

    /// The corners around a vertex, each one after the edge where the one before it starts.
    ///
    /// Where a face is turned the other way than its neighbors, the same edge leads back: the
    /// fan ends there, and may not have the corner that it started from.
    ///
    /// # Arguments
    ///
    /// * `corner` - One of the corners of the fan.
    fn fan(&self, corner: u32) -> Vec<u32> {
        let topology = &self.plan.topology;
        let vertex = self.plan.mesh.corner_vertex(corner);
        let across = |edge: u32, own: u32| match topology.edge_corners(edge) {
            [a, b] => {
                let other = if topology.corner_face(*a) == topology.corner_face(own) {
                    *b
                } else {
                    *a
                };
                let candidates = [other, topology.next(other)];
                candidates
                    .into_iter()
                    .find(|it| self.plan.mesh.corner_vertex(*it) == vertex)
            }
            _ => None,
        };
        let forward = |corner: &u32| across(self.plan.sides(*corner)[0], *corner);
        let backward = |corner: &u32| across(self.plan.sides(*corner)[1], *corner);
        let mut first = corner;
        let mut seen = vec![corner];
        while let Some(before) = backward(&first).filter(|before| !seen.contains(before)) {
            seen.push(before);
            first = before;
        }
        let mut fan = vec![first];
        while let Some(next) = fan
            .last()
            .and_then(forward)
            .filter(|next| !fan.contains(next))
        {
            fan.push(next);
        }
        fan
    }

    /// Fills the hole that a fan of faces leaves around its vertex. Nothing is needed
    /// if less than two sides are left: the border of the mesh follows the curve.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex of the old mesh.
    /// * `fan` - The corners of the fan, in order.
    fn close_fan(&mut self, vertex: u32, fan: &[u32]) {
        let sides = self.ring(vertex, fan);
        if sides.len() < 2 {
            return;
        }
        let first = fan[0];
        let face = Mix::copy(self.plan.topology.corner_face(first));
        let is_loop = sides.iter().zip(sides.iter().cycle().skip(1));
        let is_loop = is_loop
            .into_iter()
            .all(|(side, next)| side.end() == next.start());
        let is_round = sides.iter().all(|side| side.corner.is_some());
        if self.segments > 1 && sides.len() > 2 && is_loop && is_round {
            return self.patch(vertex, &sides, &face, &Mix::copy(first));
        }
        let ring = sides.iter().flat_map(|side| side.arc.iter());
        let ring = ring.map(|vertex| (*vertex, Mix::copy(first)));
        self.builder.face(ring, face);
    }

    /// What surrounds a cut vertex, in the order of a face.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex of the old mesh.
    /// * `fan` - The corners around it, in order.
    fn ring(&mut self, vertex: u32, fan: &[u32]) -> Vec<Side> {
        let at = self.plan.mesh.position(vertex);
        let mut sides = Vec::new();
        for (index, corner) in fan.iter().enumerate() {
            let points = self.points[*corner as usize].clone();
            if let [first, last] = &points[..] {
                let ends = [last.vertex, first.vertex];
                sides.push(match self.plan.bevel.target {
                    BevelTarget::Vertices => Side {
                        arc: self.arc(ends, at),
                        corner: Some(at),
                    },
                    BevelTarget::Edges => Side {
                        arc: ends.to_vec(),
                        corner: None,
                    },
                });
            }
            let edge = self.plan.sides(*corner)[0];
            if self.plan.edges[edge as usize] > 0.0 {
                let next = fan[(index + 1) % fan.len()];
                let ends = [points[0].vertex, self.point(next, true).vertex];
                sides.push(self.edge_side(edge, ends, vertex));
            }
        }
        sides.retain(|side| side.start() != side.end());
        sides
    }

    /// Fills a ring of curves with a round surface, made of one grid for each of them.
    ///
    /// With an even number of segments, grids that touch each other share a line, and
    /// all of them the center. With an odd number they share nothing: a strip of faces
    /// goes between them, and a last face fills the center.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex of the old mesh that the surface replaces.
    /// * `sides` - The curves, in order.
    /// * `face` - What the new faces are made from.
    /// * `corner` - What the corners of the new faces are made from.
    fn patch(&mut self, vertex: u32, sides: &[Side], face: &Mix, corner: &Mix) {
        let half = self.segments / 2;
        let is_even = self.segments.is_multiple_of(2);
        let grids = self.patch_grids(vertex, sides);
        let mut quad = |corners: [u32; 4]| {
            let corners = corners.map(|vertex| (vertex, corner.clone()));
            self.builder.face(corners, face.clone());
        };
        for (index, grid) in grids.iter().enumerate() {
            for along in 0..half {
                for away in 0..half {
                    let (near, far) = (&grid[along], &grid[along + 1]);
                    quad([near[away], far[away], far[away + 1], near[away + 1]]);
                }
            }
            if !is_even {
                let next = &grids[(index + 1) % grids.len()];
                for away in 0..half {
                    let (near, far) = (away, away + 1);
                    quad([
                        grid[half][near],
                        next[near][half],
                        next[far][half],
                        grid[half][far],
                    ]);
                }
            }
        }
        if !is_even {
            let ring = grids.iter().map(|grid| (grid[half][half], corner.clone()));
            self.builder.face(ring, face.clone());
        }
    }

    /// The vertices of the grids that fill a ring of curves. Those of the curves are already
    /// there, and the others are made.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex of the old mesh that the surface replaces.
    /// * `sides` - The curves, in order.
    fn patch_grids(&mut self, vertex: u32, sides: &[Side]) -> Vec<Vec<Vec<u32>>> {
        let dome = Dome::new(self, vertex, sides);
        let half = self.segments / 2;
        let is_even = self.segments.is_multiple_of(2);
        let count = sides.len();
        let mut grids: Vec<Vec<Vec<u32>>> = Vec::with_capacity(count);
        let mut center = None;
        for index in 0..count {
            let before = &sides[(index + count - 1) % count];
            let mut grid = vec![vec![0; half + 1]; half + 1];
            for (along, away) in
                (0..=half).flat_map(|along| (0..=half).map(move |away| (along, away)))
            {
                grid[along][away] = match (along, away) {
                    (_, 0) => sides[index].arc[along],
                    (0, _) => before.arc[self.segments - away],
                    _ if is_even && along == half && away == half => {
                        *center.get_or_insert_with(|| self.add(dome.center, vertex))
                    }
                    _ if is_even && away == half && index > 0 => grids[index - 1][half][along],
                    _ if is_even && along == half && index + 1 == count => grids[0][away][half],
                    _ => self.add(dome.place(self, index, along, away), vertex),
                };
            }
            grids.push(grid);
        }
        grids
    }

    /// Adds a vertex and returns its number.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is.
    /// * `from` - The vertex of the old mesh that it is made from.
    fn add(&mut self, place: Vec3, from: u32) -> u32 {
        self.builder.vertex(place, Mix::copy(from))
    }
}

/// Whether two faces have different texture coordinates on their common edge.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `start` - The corner of each face at one end of the edge.
/// * `end` - The corner of each face at the other end.
fn is_split(mesh: &EditMesh, start: [u32; 2], end: [u32; 2]) -> bool {
    mesh.uv_maps().any(|name| {
        let uv = |corner| mesh.value::<Vec2>(Domain::Corner, name, corner);
        let is_same = |[a, b]: [u32; 2]| uv(a).distance(uv(b)) < 1e-5;
        !is_same(start) || !is_same(end)
    })
}

/// A part of what surrounds a cut vertex.
pub(super) struct Side {
    pub arc: Arc,
    /// Where the curve goes, or `None` for a straight line.
    pub corner: Option<Vec3>,
}

impl Side {
    fn start(&self) -> u32 {
        self.arc[0]
    }

    fn end(&self) -> u32 {
        self.arc[self.arc.len() - 1]
    }
}
