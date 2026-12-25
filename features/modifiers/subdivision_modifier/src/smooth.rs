//! The method of Catmull and Clark, with edges that stay sharp for some levels.

use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology, names};
use glam::Vec3;

/// For how many levels edges and vertices stay sharp.
pub struct Sharpness {
    edges: Vec<f32>,
    vertices: Vec<f32>,
}

impl Sharpness {
    /// Reads the creases of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &EditMesh) -> Self {
        Self {
            edges: levels(mesh, Domain::Edge),
            vertices: levels(mesh, Domain::Vertex),
        }
    }
}

/// For how many levels each element stays sharp, from its crease. Small creases need more precision
/// than large ones, so it follows their square.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of the elements.
fn levels(mesh: &EditMesh, domain: Domain) -> Vec<f32> {
    let Some(creases) = mesh.values::<f32>(domain, names::CREASE) else {
        return vec![0.0; mesh.count(domain)];
    };
    let levels = creases.iter().map(|crease| match *crease >= 1.0 {
        true => f32::INFINITY,
        false => crease.max(0.0).powi(2) * 10.0,
    });
    levels.collect()
}

/// Subdivides the mesh once. Also returns the sharpness of what is new.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `sharp` - For how many levels its elements stay sharp.
/// * `is_simple` - Whether vertices stay where they are, so that the shape does not get round.
///
/// # Panics
///
/// Panics if `sharp` has fewer values than the mesh has elements.
pub fn subdivide(mesh: &EditMesh, sharp: &Sharpness, is_simple: bool) -> (EditMesh, Sharpness) {
    let topology = Topology::new(mesh);
    let rules = Rules {
        mesh,
        topology: &topology,
        sharp,
        faces: (0..mesh.count(Domain::Face) as u32)
            .map(|face| mesh.face_center(face))
            .collect(),
    };
    let mut builder = MeshBuilder::new(mesh);
    for vertex in 0..mesh.count(Domain::Vertex) as u32 {
        let place = match is_simple {
            true => mesh.position(vertex),
            false => rules.vertex(vertex),
        };
        builder.vertex(place, Mix::copy(vertex));
    }
    let edges = (0..).zip(mesh.edges()).map(|(edge, [a, b])| {
        let place = match is_simple {
            true => rules.middle(edge),
            false => rules.edge(edge),
        };
        builder.vertex(place, Mix::between(*a, *b, 0.5))
    });
    let edges: Vec<_> = edges.collect();
    let mut new_sharp = Vec::with_capacity(mesh.count(Domain::Edge) * 4);
    for (edge, ends) in (0..).zip(mesh.edges()) {
        for end in ends {
            builder.edge([*end, edges[edge as usize]], Mix::copy(edge));
            new_sharp.push((sharp.edges[edge as usize] - 1.0).max(0.0));
        }
    }
    for (index, face) in (0..).zip(mesh.faces()) {
        let center = Mix::average(face.vertices());
        let center = builder.vertex(rules.faces[index as usize], center);
        let middle = Mix::average(face.indices());
        for corner in face.indices() {
            let (before, after) = (topology.previous(corner), topology.next(corner));
            let side = |corner| edges[mesh.corner_edge(corner) as usize];
            let corners = [
                (mesh.corner_vertex(corner), Mix::copy(corner)),
                (side(corner), Mix::between(corner, after, 0.5)),
                (center, middle.clone()),
                (side(before), Mix::between(before, corner, 0.5)),
            ];
            builder.face(corners, Mix::copy(index));
        }
    }
    let mesh = builder.finish();
    new_sharp.resize(mesh.count(Domain::Edge), 0.0);
    let vertices = sharp.vertices.iter().map(|levels| (levels - 1.0).max(0.0));
    let mut vertices: Vec<_> = vertices.collect();
    vertices.resize(mesh.count(Domain::Vertex), 0.0);
    let new_sharp = Sharpness {
        edges: new_sharp,
        vertices,
    };
    (mesh, new_sharp)
}

struct Rules<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    sharp: &'a Sharpness,
    /// The center of each face.
    faces: Vec<Vec3>,
}

impl Rules<'_> {
    /// The middle of an edge.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn middle(&self, edge: u32) -> Vec3 {
        let [a, b] = self.mesh.edges()[edge as usize].map(|end| self.mesh.position(end));
        a.midpoint(b)
    }

    /// How sharp an edge is for this level, from 0 to 1. The borders of a mesh are
    /// always sharp.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn is_sharp(&self, edge: u32) -> f32 {
        match self.topology.edge_corners(edge).len() {
            2 => self.sharp.edges[edge as usize].min(1.0),
            _ => 1.0,
        }
    }

    /// Where the new vertex of an edge is.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn edge(&self, edge: u32) -> Vec3 {
        let middle = self.middle(edge);
        let faces = self.topology.edge_faces(edge);
        let faces: Vec3 = faces.map(|face| self.faces[face as usize]).sum();
        let sharp = self.is_sharp(edge);
        match sharp < 1.0 {
            true => ((middle * 2.0 + faces) / 4.0).lerp(middle, sharp),
            false => middle,
        }
    }

    /// Where a vertex goes. The more it is sharp, the less it moves.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn vertex(&self, vertex: u32) -> Vec3 {
        let stays = self.sharp.vertices[vertex as usize].min(1.0);
        match stays < 1.0 {
            true => self
                .along_edges(vertex)
                .lerp(self.mesh.position(vertex), stays),
            false => self.mesh.position(vertex),
        }
    }

    /// Where a vertex goes from the edges around it. One between two sharp edges is on a line, and follows it.
    /// With more of them, it is a corner and stays.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn along_edges(&self, vertex: u32) -> Vec3 {
        let place = self.mesh.position(vertex);
        let edges = self.topology.vertex_edges(vertex);
        let sharp = edges.iter().filter(|edge| self.is_sharp(**edge) > 0.0);
        let sharp: Vec<_> = sharp.copied().collect();
        match sharp[..] {
            [] | [_] => self.round(vertex, edges),
            [a, b] => {
                let line = (place * 2.0 + self.middle(a) + self.middle(b)) / 4.0;
                let strength = (self.is_sharp(a) + self.is_sharp(b)) / 2.0;
                match strength < 1.0 {
                    true => self.round(vertex, edges).lerp(line, strength),
                    false => line,
                }
            }
            _ => {
                let total: f32 = sharp.iter().map(|edge| self.is_sharp(*edge)).sum();
                let strength = total / sharp.len() as f32;
                match strength < 1.0 {
                    true => self.round(vertex, edges).lerp(place, strength),
                    false => place,
                }
            }
        }
    }

    /// Where a vertex goes when none of its edges is sharp.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `edges` - The edges around it.
    fn round(&self, vertex: u32, edges: &[u32]) -> Vec3 {
        let place = self.mesh.position(vertex);
        let faces = self.topology.vertex_faces(vertex);
        let faces: Vec<_> = faces.map(|face| self.faces[face as usize]).collect();
        if faces.is_empty() || edges.is_empty() {
            return place;
        }
        let count = edges.len() as f32;
        let faces = faces.iter().sum::<Vec3>() / faces.len() as f32;
        let middles = edges.iter().map(|edge| self.middle(*edge)).sum::<Vec3>() / count;
        (faces + middles * 2.0 + place * (count - 3.0)) / count
    }
}
