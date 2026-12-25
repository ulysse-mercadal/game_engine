use super::{Bevel, BevelTarget};
use edit_mesh_types::{Domain, EditMesh, Topology};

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
    /// Widths are multiplied by it.
    pub scale: f32,
}

impl<'a> Plan<'a> {
    pub fn new(mesh: &'a EditMesh, bevel: Bevel, weight: impl Fn(u32) -> f32) -> Self {
        let topology = Topology::new(mesh);
        let width = |index| (weight(index) * bevel.width).max(0.0);
        let edges = 0..mesh.count(Domain::Edge) as u32;
        let has_two_faces = |edge| match topology.edge_corners(edge) {
            // They must turn the same way, for their sides to be opposite.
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

    /// Next to an edge that is cut, a vertex slides until it is at the right distance from it.
    fn follow_neighbors(&mut self) {
        let mut sums = vec![[(0.0, 0.0); 2]; self.slides.len()];
        for corner in 0..self.mesh.count(Domain::Corner) as u32 {
            let [before, after] = self.sides(corner);
            let widths = [before, after].map(|edge| self.edges[edge as usize]);
            let (slid, width) = match widths {
                [0.0, width] if width > 0.0 => (before, width),
                [width, 0.0] if width > 0.0 => (after, width),
                _ => continue,
            };
            let vertex = self.mesh.corner_vertex(corner);
            let sum = &mut sums[slid as usize][self.end_of(slid, vertex)];
            sum.0 += width / self.sine(corner);
            sum.1 += 1.0;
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
    pub fn sides(&self, corner: u32) -> [u32; 2] {
        let before = self.topology.previous(corner);
        [before, corner].map(|corner| self.mesh.corner_edge(corner))
    }

    fn end_of(&self, edge: u32, vertex: u32) -> usize {
        usize::from(self.mesh.edges()[edge as usize][1] == vertex)
    }

    pub fn length(&self, edge: u32) -> f32 {
        let [a, b] = self.mesh.edges()[edge as usize].map(|end| self.mesh.position(end));
        a.distance(b)
    }

    /// Of the angle of a corner. Never close to 0, where vertices would go very far.
    fn sine(&self, corner: u32) -> f32 {
        let place = |corner| self.mesh.position(self.mesh.corner_vertex(corner));
        let at = place(corner);
        let before = (place(self.topology.previous(corner)) - at).normalize_or_zero();
        let after = (place(self.topology.next(corner)) - at).normalize_or_zero();
        before.cross(after).length().max(0.05)
    }

    pub fn moved(&self, corner: u32) -> Moved {
        let vertex = self.mesh.corner_vertex(corner);
        let [before, after] = self.sides(corner);
        let [cut_before, cut_after] = [before, after].map(|edge| self.edges[edge as usize]);
        let slide = |edge: u32| self.slides[edge as usize][self.end_of(edge, vertex)];
        // At a distance from both sides: along each of them, to be far from the other.
        Moved {
            before: match cut_after > 0.0 {
                true if cut_before > 0.0 => cut_after / self.sine(corner),
                _ => slide(before),
            },
            after: match cut_before > 0.0 {
                true if cut_after > 0.0 => cut_before / self.sine(corner),
                _ => slide(after),
            },
        }
    }

    /// Finds how wide it can be before two vertices of a side meet.
    pub fn clamp(&mut self) {
        let mut scale = 1.0_f32;
        for corner in 0..self.mesh.count(Domain::Corner) as u32 {
            let edge = self.mesh.corner_edge(corner);
            let used = self.moved(corner).after + self.moved(self.topology.next(corner)).before;
            if used > 0.0 {
                scale = scale.min(self.length(edge) / used);
            }
        }
        self.scale = scale;
    }
}
