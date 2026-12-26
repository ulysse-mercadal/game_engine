use crate::joint::{Joint, Limb, Ring, across, carried, link};
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology, names};
use glam::Vec3;
use mesh_tools_types::{CrossedLines, flatten, smooth};
use std::cmp::Reverse;
use std::collections::VecDeque;

/// A skin cannot be thinner than this.
const THINNEST: f32 = 1e-4;
/// How much two faces of a branch can turn from each other to be in the same plane, in radians.
const FLAT: f32 = 1e-3;

/// The edges of a mesh, seen as bones.
pub struct Skeleton<'a> {
    mesh: &'a EditMesh,
    /// The edges around each vertex that have a length, with the one that is at the other end.
    links: Vec<Vec<[u32; 2]>>,
    /// The thickness of the skin around each vertex.
    radiuses: Vec<f32>,
}

/// Where the skeleton comes to a vertex from.
#[derive(Clone, Copy)]
struct Step {
    vertex: u32,
    /// Where the limb goes, of length 1, with its side. `None` for the first vertex.
    from: Option<[Vec3; 2]>,
}

impl<'a> Skeleton<'a> {
    /// Finds the bones of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `radius` - From an edge to its skin, where the thickness is 1.
    pub fn new(mesh: &'a EditMesh, radius: f32) -> Self {
        let topology = Topology::new(mesh);
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let links = vertices.clone().map(|vertex| {
            let edges = topology.vertex_edges(vertex).iter().map(|edge| {
                let [a, b] = mesh.edges()[*edge as usize];
                [*edge, if a == vertex { b } else { a }]
            });
            let has_length = |other: u32| {
                let way = mesh.position(other) - mesh.position(vertex);
                way.try_normalize().is_some() && way.length() > THINNEST
            };
            edges.filter(|[_, other]| has_length(*other)).collect()
        });
        let thickness = mesh.values::<f32>(Domain::Vertex, names::THICKNESS);
        let radiuses = vertices.map(|vertex| {
            let thickness = thickness.map(|values| values[vertex as usize]);
            let thickness = thickness.filter(|thickness| *thickness > 0.0);
            (radius * thickness.unwrap_or(1.0)).max(THINNEST)
        });
        Self {
            mesh,
            links: links.collect(),
            radiuses: radiuses.collect(),
        }
    }

    /// The skin around all the bones.
    ///
    /// # Arguments
    ///
    /// * `roundness` - How much to smooth the branches, from 0 to 1.
    pub fn skin(&self, roundness: f32) -> EditMesh {
        let mut builder = MeshBuilder::new(self.mesh);
        let mut rings = vec![[None; 2]; self.mesh.count(Domain::Edge)];
        let mut are_round = Vec::new();
        let mut others = Vec::new();
        for (vertex, joint) in self.joints() {
            let first = builder.vertex_count() as u32;
            for place in &joint.places {
                builder.vertex(self.mesh.position(vertex) + *place, Mix::copy(vertex));
                are_round.push(joint.is_branch);
            }
            for ([edge, other], ring) in self.links[vertex as usize].iter().zip(&joint.rings) {
                let end = usize::from(vertex > *other);
                rings[*edge as usize][end] = Some(ring.map(|corner| corner + first));
            }
            for mut face in joint.faces {
                face.iter_mut().for_each(|corner| *corner += first);
                match joint.is_branch {
                    true => add_face(&mut builder, &face),
                    false => others.push(face),
                }
            }
        }
        let branches = builder.face_count() as u32;
        others.iter().for_each(|face| add_face(&mut builder, face));
        for ends in rings {
            add_tube(&mut builder, ends);
        }
        let mut skin = joined(&builder.finish(), branches);
        let amount = |vertex: u32| {
            if are_round[vertex as usize] {
                roundness
            } else {
                0.0
            }
        };
        smooth(&mut skin, amount, 1);
        skin
    }

    /// The skin around each vertex. In each part of the skeleton, it starts from the vertex that has the
    /// most edges, and goes along them for the skin not to twist.
    fn joints(&self) -> Vec<(u32, Joint)> {
        let mut order: Vec<_> = (0..self.links.len() as u32).collect();
        order.sort_by_key(|vertex| Reverse(self.links[*vertex as usize].len()));
        let mut is_known = vec![false; self.links.len()];
        let mut joints = Vec::new();
        for vertex in order {
            if std::mem::replace(&mut is_known[vertex as usize], true) {
                continue;
            }
            let mut waiting = VecDeque::from([Step { vertex, from: None }]);
            while let Some(step) = waiting.pop_front() {
                let limbs = self.limbs(step);
                let links = self.links[step.vertex as usize].iter().zip(&limbs);
                let next = links.filter(|([_, other], _)| {
                    !std::mem::replace(&mut is_known[*other as usize], true)
                });
                waiting.extend(next.map(|([_, other], limb)| Step {
                    vertex: *other,
                    from: Some([limb.along, limb.side]),
                }));
                let radius = self.radiuses[step.vertex as usize];
                joints.push((step.vertex, Joint::new(&limbs, radius)));
            }
        }
        joints
    }

    /// The limbs of a vertex.
    ///
    /// # Arguments
    ///
    /// * `step` - The vertex, and where the skeleton comes to it from.
    fn limbs(&self, step: Step) -> Vec<Limb> {
        let center = self.mesh.position(step.vertex);
        let links = &self.links[step.vertex as usize];
        let ways = links
            .iter()
            .map(|[_, other]| self.mesh.position(*other) - center);
        let ways: Vec<_> = ways.collect();
        let first = match (step.from, &ways[..]) {
            (Some(from), _) => Some(from),
            (None, [one, _]) => {
                let along = -one.normalize();
                Some([along, across(along)])
            }
            _ => None,
        };
        let limbs = ways.into_iter().map(|way| {
            let along = way.normalize();
            let side = match first {
                Some([from, side]) if along.dot(from) < -0.9999 => {
                    side.reject_from(along).normalize()
                }
                Some([from, side]) => carried(from, along, side),
                None => across(along),
            };
            Limb {
                along,
                length: way.length(),
                side,
            }
        });
        limbs.collect()
    }
}

/// Adds a face of the skin.
///
/// # Arguments
///
/// * `builder` - Where to add it.
/// * `corners` - Its vertices.
fn add_face(builder: &mut MeshBuilder<'_>, corners: &[u32]) {
    let corners = corners.iter().map(|corner| (*corner, Mix::nothing()));
    builder.face(corners, Mix::nothing());
}

/// Adds the skin of an edge.
///
/// # Arguments
///
/// * `builder` - Where to add it.
/// * `ends` - The ring at each end. An edge without length has none.
fn add_tube(builder: &mut MeshBuilder<'_>, ends: [Option<Ring<u32>>; 2]) {
    let [Some(one), Some(other)] = ends else {
        return;
    };
    let faces = link([one, other], |vertex| builder.position(vertex));
    faces.iter().for_each(|face| add_face(builder, face));
}

/// The skin with a single face for the triangles of a branch that are in the same plane.
///
/// # Arguments
///
/// * `skin` - The skin.
/// * `branches` - How many faces are in branches. They are the first ones.
fn joined(skin: &EditMesh, branches: u32) -> EditMesh {
    let topology = Topology::new(skin);
    flatten(skin, FLAT, CrossedLines::default(), |domain, element| {
        domain == Domain::Edge && topology.edge_faces(element).all(|face| face < branches)
    })
}
