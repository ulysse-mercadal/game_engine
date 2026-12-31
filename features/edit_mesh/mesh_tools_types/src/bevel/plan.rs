use super::{Bevel, BevelTarget};
use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Vec3;

/// The lowest sine of a corner that has a direction in the middle of its sides. Vertices would go very far below it.
const LOWEST_SINE: f32 = 0.05;

/// Where a corner of a face goes: how far along the side that comes before it, and the one that
/// comes after, for a width of 1.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Moved {
    pub before: f32,
    pub after: f32,
}

pub(super) struct Plan<'a> {
    pub mesh: &'a EditMesh,
    pub topology: Topology,
    pub bevel: Bevel,
    /// The width of each edge that is cut, or 0.
    pub edges: Vec<f32>,
    /// Vertices that are replaced.
    pub is_cut: Vec<bool>,
    /// How far the vertices go along the edges that are not cut, from their first end and from
    /// the other one.
    pub slides: Vec<[f32; 2]>,
    /// How far these vertices also go away from the edge, where it goes straight on from one that is cut.
    asides: Vec<[Vec3; 2]>,
    /// Widths are multiplied by it.
    pub scale: f32,
}

impl<'a> Plan<'a> {
    /// Finds what to cut and how far everything goes. An edge is only cut if it has two
    /// faces that turn the same way, for their sides to be opposite.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `bevel` - The settings.
    /// * `weight` - Gives for each edge, or each vertex, the part of the width that it gets.
    pub fn new(mesh: &'a EditMesh, bevel: Bevel, weight: impl Fn(u32) -> f32) -> Self {
        let topology = Topology::new(mesh);
        let width = |index| (weight(index) * bevel.width).max(0.0);
        let edges = 0..mesh.count(Domain::Edge) as u32;
        let has_two_faces = |edge| match topology.edge_corners(edge) {
            [a, b] => mesh.corner_vertex(*a) != mesh.corner_vertex(*b),
            _ => false,
        };
        let edges = edges.map(|edge| match bevel.target {
            BevelTarget::Edges if has_two_faces(edge) => width(edge),
            _ => 0.0,
        });
        let edges: Vec<_> = edges.collect();
        let widest = |vertex: u32| match bevel.target {
            BevelTarget::Vertices => width(vertex),
            BevelTarget::Edges => {
                let edges_around = topology.vertex_edges(vertex).iter();
                edges_around
                    .map(|edge| edges[*edge as usize])
                    .fold(0.0, f32::max)
            }
        };
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let widest: Vec<_> = vertices.map(widest).collect();
        let slides = mesh.edges().iter().zip(&edges).map(|(ends, width)| {
            if *width > 0.0 {
                return [0.0; 2];
            }
            ends.map(|end| widest[end as usize])
        });
        let mut plan = Self {
            slides: slides.collect(),
            asides: vec![[Vec3::ZERO; 2]; mesh.count(Domain::Edge)],
            is_cut: widest.iter().map(|width| *width > 0.0).collect(),
            mesh,
            topology,
            bevel,
            edges,
            scale: 1.0,
        };
        plan.follow_neighbors();
        plan
    }

    /// Next to an edge that is cut, a vertex slides until it is at the right distance from it. It cannot where its own edge
    /// goes straight on from this one, so it goes inside of their face instead. If they are straight in both faces, the cut
    /// ends in a point on the edge.
    fn follow_neighbors(&mut self) {
        let mut sums = vec![[(0.0, 0.0); 2]; self.slides.len()];
        let mut straight = vec![[(Vec3::ZERO, 0); 2]; self.slides.len()];
        for corner in 0..self.mesh.count(Domain::Corner) as u32 {
            let [before, after] = self.sides(corner);
            let widths = [before, after].map(|edge| self.edges[edge as usize]);
            let (slid, width) = match widths {
                [0.0, width] if width > 0.0 => (before, width),
                [width, 0.0] if width > 0.0 => (after, width),
                _ => continue,
            };
            let end = self.end_of(slid, self.mesh.corner_vertex(corner));
            if self.is_straight(corner) {
                let aside = &mut straight[slid as usize][end];
                aside.0 += self.inside(corner) * width;
                aside.1 += 1;
                continue;
            }
            let sum = &mut sums[slid as usize][end];
            sum.0 += width / self.sine(corner);
            sum.1 += 1.0;
        }
        let ends = self.slides.iter_mut().zip(&mut self.asides);
        for ((slides, asides), straight) in ends.zip(straight) {
            for (end, (aside, _)) in (0..).zip(straight).filter(|(_, (_, count))| *count == 1) {
                slides[end] = 0.0;
                asides[end] = aside;
            }
        }
        for (slides, sums) in self.slides.iter_mut().zip(sums) {
            for (slide, (sum, count)) in slides.iter_mut().zip(sums) {
                if count > 0.0 {
                    *slide = sum / count;
                }
            }
        }
    }

    /// The edge that comes to a corner of a face, and the one that leaves it.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    pub fn sides(&self, corner: u32) -> [u32; 2] {
        let before = self.topology.previous(corner);
        [before, corner].map(|corner| self.mesh.corner_edge(corner))
    }

    /// Which end of an edge a vertex is, 0 or 1.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    /// * `vertex` - One of its ends.
    fn end_of(&self, edge: u32, vertex: u32) -> usize {
        usize::from(self.mesh.edges()[edge as usize][1] == vertex)
    }

    /// The length of an edge.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    pub fn length(&self, edge: u32) -> f32 {
        let [a, b] = self.mesh.edges()[edge as usize].map(|end| self.mesh.position(end));
        a.distance(b)
    }

    /// The directions from a corner to the one before it and to the one after it.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn directions(&self, corner: u32) -> [Vec3; 2] {
        let place = |corner| self.mesh.position(self.mesh.corner_vertex(corner));
        let ends = [self.topology.previous(corner), self.topology.next(corner)];
        ends.map(|end| (place(end) - place(corner)).normalize_or_zero())
    }

    /// The sine of the angle of a corner. Never close to 0, where vertices would go
    /// very far.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn sine(&self, corner: u32) -> f32 {
        let [before, after] = self.directions(corner);
        before.cross(after).length().max(LOWEST_SINE)
    }

    /// Whether both sides of a corner are in a straight line, or almost.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    pub fn is_straight(&self, corner: u32) -> bool {
        let [before, after] = self.directions(corner);
        before.dot(after) < 0.0 && before.cross(after).length() < LOWEST_SINE
    }

    /// The direction from a straight corner to the inside of its face.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn inside(&self, corner: u32) -> Vec3 {
        let [before, after] = self.directions(corner);
        let normal = self.mesh.face_normal(self.topology.corner_face(corner));
        normal.cross(after - before).normalize_or_zero()
    }

    /// How far a corner goes away from its sides, where they are in a straight line and both are cut.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    pub fn moved_inside(&self, corner: u32) -> Vec3 {
        let [before, after] = self.sides(corner).map(|edge| self.edges[edge as usize]);
        self.inside(corner) * before.midpoint(after)
    }

    /// How far a vertex goes away from an edge that is not cut, besides sliding along it.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    /// * `vertex` - One of its ends.
    pub fn aside(&self, edge: u32, vertex: u32) -> Vec3 {
        self.asides[edge as usize][self.end_of(edge, vertex)]
    }

    /// Whether the face goes around its corner, like the inside of an L.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn is_hollow(&self, corner: u32) -> bool {
        let [before, after] = self.directions(corner);
        let normal = self.mesh.face_normal(self.topology.corner_face(corner));
        after.cross(before).dot(normal) < 0.0
    }

    /// How far a corner moves along each of its sides. Between two sides that are cut,
    /// it stays at the right distance from both, so how far it goes along each one
    /// depends on the other. It goes backwards at a hollow corner, whose inside is
    /// behind it, and along none of them between two sides in a straight line.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    pub fn moved(&self, corner: u32) -> Moved {
        let vertex = self.mesh.corner_vertex(corner);
        let [before, after] = self.sides(corner);
        let [cut_before, cut_after] = [before, after].map(|edge| self.edges[edge as usize]);
        let slide = |edge: u32| self.slides[edge as usize][self.end_of(edge, vertex)];
        if cut_before > 0.0 && cut_after > 0.0 && self.is_straight(corner) {
            return Moved::default();
        }
        if cut_before > 0.0 && cut_after > 0.0 {
            let side = if self.is_hollow(corner) { -1.0 } else { 1.0 };
            let part = side / self.sine(corner);
            return Moved {
                before: cut_after * part,
                after: cut_before * part,
            };
        }
        Moved {
            before: slide(before),
            after: slide(after),
        }
    }

    /// How much of the sides before and after a corner is gone. When one of them is
    /// cut, the corner only has one new vertex, so moving along a side also goes along
    /// the other one.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn used(&self, corner: u32) -> [f32; 2] {
        let Moved { before, after } = self.moved(corner);
        let is_cut = self
            .sides(corner)
            .map(|edge| self.edges[edge as usize] > 0.0);
        if is_cut == [false; 2] {
            return [before, after];
        }
        let [to_before, to_after] = self.directions(corner);
        let shared = to_before.dot(to_after);
        [before + after * shared, after + before * shared]
    }

    /// About how many faces there will be.
    pub fn size(&self) -> usize {
        let segments = self.bevel.segments.max(1) as usize;
        let edges = self.edges.iter().filter(|width| **width > 0.0).count();
        let vertices = (0..).zip(&self.is_cut).filter(|(_, is_cut)| **is_cut);
        let corners = vertices.map(|(vertex, _)| self.topology.vertex_corners(vertex).len());
        let corners: usize = corners.sum();
        let of_corner = (segments / 2 + 1).saturating_mul(segments / 2 + 1);
        let new = edges.saturating_mul(segments);
        let new = new.saturating_add(corners.saturating_mul(of_corner));
        new.saturating_add(self.mesh.count(Domain::Face))
    }

    /// How far a straight corner goes inside of its face, for a scale of 1. Zero for the other corners.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn sunk(&self, corner: u32) -> Vec3 {
        let vertex = self.mesh.corner_vertex(corner);
        let [before, after] = self.sides(corner);
        match [before, after].map(|edge| self.edges[edge as usize] > 0.0) {
            [false, false] => Vec3::ZERO,
            _ if !self.is_straight(corner) => Vec3::ZERO,
            [true, true] => self.moved_inside(corner),
            [true, false] => self.aside(after, vertex),
            [false, true] => self.aside(before, vertex),
        }
    }

    /// The scale that brings a straight corner to the side of its face that is in front of it. This side comes closer too if
    /// it is cut. Infinite for the other corners.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn room(&self, corner: u32) -> f32 {
        let sunk = self.sunk(corner);
        let Some(forward) = sunk.try_normalize() else {
            return f32::INFINITY;
        };
        let face = self.topology.corner_face(corner);
        let beside = self.mesh.face_normal(face).cross(forward);
        let at = self.mesh.position(self.mesh.corner_vertex(corner));
        let own = [self.topology.previous(corner), corner];
        let others = self.mesh.face(face).indices();
        let scales = others.filter(|other| !own.contains(other)).map(|other| {
            let ends = [other, self.topology.next(other)];
            let ends = ends.map(|end| self.mesh.position(self.mesh.corner_vertex(end)) - at);
            let [a, b] = ends.map(|end| end.dot(beside));
            let is_crossed = (a > 0.0) != (b > 0.0);
            let distance = ends[0].lerp(ends[1], a / (a - b)).dot(forward);
            if !is_crossed || distance <= 0.0 {
                return f32::INFINITY;
            }
            let slope = ends[0].distance(ends[1]) / (a - b).abs();
            let width = self.edges[self.mesh.corner_edge(other) as usize];
            distance / (sunk.length() + width * slope)
        });
        scales.fold(f32::INFINITY, f32::min)
    }

    /// Finds how wide it can be before two vertices of a side meet, or a vertex goes through its face.
    pub fn clamp(&mut self) {
        let mut scale = 1.0_f32;
        for corner in 0..self.mesh.count(Domain::Corner) as u32 {
            let edge = self.mesh.corner_edge(corner);
            let used = self.used(corner)[1] + self.used(self.topology.next(corner))[0];
            if used > 0.0 {
                scale = scale.min(self.length(edge) / used);
            }
            scale = scale.min(self.room(corner));
        }
        self.scale = scale;
    }
}
