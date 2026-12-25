use edit_mesh_types::{Domain, EditMesh, Mix, Topology, triangulate};
use glam::DVec3;
use std::collections::HashMap;

/// A part of a corner that is smaller than this is a rounding error.
const SMALLEST_PART: f64 = 1e-5;
/// How far from an edge its pieces can be, as a part of its length.
const ON_EDGE: f64 = 1e-4;

/// The faces of a mesh, prepared to find what a point of them is made from.
pub struct Sources<'a> {
    mesh: &'a EditMesh,
    /// The corners of the triangles that each face is cut in.
    triangles: Vec<Vec<[u32; 3]>>,
    /// The edges between two faces. The lowest face comes first.
    edges: HashMap<[u32; 2], Vec<u32>>,
}

impl<'a> Sources<'a> {
    /// Cuts the faces, and looks at which ones touch each other.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one with the faces.
    pub fn new(mesh: &'a EditMesh) -> Self {
        let triangles = mesh.faces().map(|face| {
            let points = face.vertices().map(|vertex| mesh.position(vertex));
            let triangles = triangulate(&points.collect::<Vec<_>>()).into_iter();
            let start = face.indices().start;
            let triangles = triangles.map(|sides| sides.map(|side| start + side as u32));
            triangles.collect()
        });
        let topology = Topology::new(mesh);
        let mut edges: HashMap<_, Vec<_>> = HashMap::new();
        for edge in 0..mesh.count(Domain::Edge) as u32 {
            let mut faces = topology.edge_faces(edge);
            if let (Some(one), Some(other)) = (faces.next(), faces.next()) {
                let faces = [one.min(other), one.max(other)];
                edges.entry(faces).or_default().push(edge);
            }
        }
        Self {
            mesh,
            triangles: triangles.collect(),
            edges,
        }
    }

    /// The corners that a point of a face is made from.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `place` - The point.
    pub fn corners(&self, face: u32, place: DVec3) -> Mix {
        let triangles = self.triangles[face as usize].iter();
        let parts = triangles.filter_map(|corners| {
            let points = corners.map(|corner| self.place(self.mesh.corner_vertex(corner)));
            Some((corners, parts(points, place)?))
        });
        let closest = parts.max_by(|(_, one), (_, other)| {
            let lowest = [one, other].map(|parts| parts[0].min(parts[1]).min(parts[2]));
            lowest[0].total_cmp(&lowest[1])
        });
        let Some((corners, parts)) = closest else {
            return Mix::copy(self.mesh.face(face).indices().start);
        };
        let parts = corners.iter().zip(parts);
        let parts = parts.filter(|(_, part)| *part > SMALLEST_PART);
        let parts: Vec<_> = parts.map(|(corner, part)| (*corner, part as f32)).collect();
        match parts[..] {
            [(corner, _)] => Mix::copy(corner),
            _ => Mix::weighted(parts),
        }
    }

    /// The edge that a piece of it comes from. `None` if it is a new one.
    ///
    /// # Arguments
    ///
    /// * `faces` - The faces on both sides.
    /// * `ends` - Where the piece is.
    pub fn edge(&self, faces: [u32; 2], ends: [DVec3; 2]) -> Option<u32> {
        let [one, other] = faces;
        let edges = self.edges.get(&[one.min(other), one.max(other)])?;
        let mut edges = edges.iter().copied();
        edges.find(|edge| {
            let [a, b] = self.mesh.edges()[*edge as usize].map(|end| self.place(end));
            let side = b - a;
            let length = side.length_squared().max(f64::MIN_POSITIVE);
            ends.iter().all(|end| {
                let along = ((end - a).dot(side) / length).clamp(0.0, 1.0);
                end.distance_squared(a + side * along) <= ON_EDGE * ON_EDGE * length
            })
        })
    }

    /// Where a vertex is.
    ///
    /// # Arguments
    ///
    /// * `vertex` - A vertex of the mesh.
    fn place(&self, vertex: u32) -> DVec3 {
        self.mesh.position(vertex).as_dvec3()
    }
}

/// How much each corner of a triangle counts at a point. They add up to 1, and some are negative
/// outside. `None` if the triangle has no surface.
///
/// # Arguments
///
/// * `corners` - Where the corners are.
/// * `place` - The point, in the plane of the triangle.
fn parts(corners: [DVec3; 3], place: DVec3) -> Option<[f64; 3]> {
    let [a, b, c] = corners;
    let normal = (b - a).cross(c - a);
    let size = normal.length_squared();
    let part = |from: DVec3, to: DVec3| (to - from).cross(place - from).dot(normal) / size;
    (size > 0.0).then(|| [part(b, c), part(c, a), part(a, b)])
}
