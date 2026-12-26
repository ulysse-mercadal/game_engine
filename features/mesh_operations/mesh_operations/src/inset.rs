use crate::common::{region_border, selected_faces, with_selection};
use crate::extrude::ring_faces;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology, names};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, groups, inset_point};
use modeling_types::{Gesture, Operation, OperationError};
use std::collections::{HashMap, HashSet};

/// Adds a band inside of the selected faces, along their border, or around them.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.inset")]
pub struct Inset {
    /// The width of the band, in meters.
    pub thickness: f32,
    /// How far the inside moves out of the surface.
    pub depth: f32,
    /// Each face gets its own band, instead of one around all of them.
    pub each_face: bool,
    /// The band goes around the selected faces instead, and leaves them whole. Not with `each_face`.
    pub goes_out: bool,
    /// Also adds the band where the surface stops. Not with `each_face`.
    pub follows_borders: bool,
    /// Moves sharp corners farther, for the band to be as wide everywhere.
    pub is_even: bool,
}

impl Default for Inset {
    fn default() -> Self {
        Self {
            thickness: 0.0,
            depth: 0.0,
            each_face: false,
            goes_out: false,
            follows_borders: true,
            is_even: true,
        }
    }
}

impl Operation for Inset {
    /// It grows when the mouse comes closer to the center.
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            thickness: gesture.typed.unwrap_or(-gesture.away).max(0.0),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let topology = Topology::new(mesh);
        if self.each_face {
            let place = |corner| {
                let normal = mesh.face_normal(topology.corner_face(corner));
                let start = mesh.position(mesh.corner_vertex(corner));
                let moved = inset_point(mesh, &topology, corner, self.thickness) - start;
                let moved = match self.is_even {
                    true => moved,
                    false => moved.clamp_length_max(self.thickness),
                };
                start + moved + normal * self.depth
            };
            return Ok(ring_faces(mesh, &selection, place));
        }
        if self.goes_out {
            return Ok(self.around(mesh, &topology, &selection.faces));
        }
        let mut border = region_border(&topology, &selection.faces, mesh.count(Domain::Edge));
        if !self.follows_borders {
            border.retain(|corner| topology.edge_corners(mesh.corner_edge(*corner)).len() > 1);
        }
        let mesh = self.region(mesh, &topology, &selection.faces, &border);
        Ok(with_faces(mesh, &selection.faces))
    }
}

impl Inset {
    /// Makes a border around the selected faces, in those that touch them. The selected faces only move by the
    /// depth.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `faces` - Whether each face is selected.
    fn around(&self, mesh: &EditMesh, topology: &Topology, faces: &[bool]) -> EditMesh {
        let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
        let is_other = |face: usize| !faces[face] && hidden.is_none_or(|hidden| !hidden[face]);
        let others: Vec<_> = (0..faces.len()).map(is_other).collect();
        let mut border = region_border(topology, &others, mesh.count(Domain::Edge));
        border.retain(|corner| {
            let mut around = topology.edge_faces(mesh.corner_edge(*corner));
            around.any(|face| faces[face as usize])
        });
        let flat = Self {
            depth: 0.0,
            ..self.clone()
        };
        let mut mesh = with_faces(flat.region(mesh, topology, &others, &border), faces);
        let mut lift: HashMap<u32, Vec3> = HashMap::new();
        for face in (0..faces.len()).filter(|face| faces[*face]) {
            let normal = mesh.face_normal(face as u32);
            let corners = mesh.face(face as u32);
            corners
                .vertices()
                .for_each(|vertex| *lift.entry(vertex).or_default() += normal);
        }
        for (vertex, normal) in lift {
            mesh.positions_mut()[vertex as usize] += normal.normalize_or_zero() * self.depth;
        }
        mesh
    }

    /// Makes a border inside some faces, taken together. Vertices of the border
    /// are then there twice, and those inside only move. Faces that only touch each
    /// other at a vertex each have their own one inside.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `faces` - Whether each face is one of them.
    /// * `border` - The corners where the edges that get a border start.
    fn region(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        faces: &[bool],
        border: &[u32],
    ) -> EditMesh {
        let fan_of = fans(mesh, topology, faces);
        let mut builder = MeshBuilder::new(mesh);
        for vertex in 0..mesh.count(Domain::Vertex) as u32 {
            builder.copy_vertex(vertex);
        }
        let ways = self.ways(mesh, topology, faces, border, &fan_of);
        let corners = (0..faces.len() as u32).filter(|face| faces[*face as usize]);
        let corners = corners.flat_map(|face| mesh.face(face).indices());
        let corners: Vec<_> = corners.collect();
        let inside = self.move_inside(mesh, &mut builder, topology, &corners, &fan_of, &ways);
        let inside = |corner: u32| inside[&fan_of[corner as usize]];
        for (edge, ends) in (0..).zip(mesh.edges()) {
            let mut around = topology.edge_faces(edge).peekable();
            let is_outside = |face| !faces[face as usize];
            if around.peek().is_none() || around.any(is_outside) {
                builder.edge(*ends, Mix::copy(edge));
            }
        }
        for index in 0..mesh.count(Domain::Face) as u32 {
            let face = mesh.face(index);
            let moved = |vertex: u32| {
                let mut corners = face.vertices().zip(face.indices());
                let found = corners.find(|(other, _)| *other == vertex);
                found.map_or(vertex, |(_, corner)| inside(corner))
            };
            match faces[index as usize] {
                true => builder.copy_face(index, moved),
                false => builder.copy_face(index, |vertex| vertex),
            };
        }
        for corner in border {
            let next = topology.next(*corner);
            let [a, b] = [*corner, next].map(|corner| mesh.corner_vertex(corner));
            let ring = [
                (a, *corner),
                (b, next),
                (inside(next), next),
                (inside(*corner), *corner),
            ];
            let ring = ring.map(|(vertex, corner)| (vertex, Mix::copy(corner)));
            let edge = mesh.corner_edge(*corner);
            builder.edge([a, b], Mix::copy(edge));
            builder.face(ring, Mix::copy(topology.corner_face(*corner)));
        }
        builder.finish()
    }

    /// How far each fan of the border goes for a band of one meter.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `faces` - Whether each face gets the band.
    /// * `border` - The corners where the edges of the border start.
    /// * `fan_of` - The fan of each corner.
    fn ways(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        faces: &[bool],
        border: &[u32],
        fan_of: &[u32],
    ) -> HashMap<u32, Vec3> {
        let inward = inward(mesh, topology, border, fan_of);
        let mut ways: HashMap<u32, Vec3> = inward
            .iter()
            .map(|(fan, directions)| match self.is_even {
                true => (*fan, meeting(directions)),
                false => (*fan, directions.iter().sum::<Vec3>().normalize_or_zero()),
            })
            .collect();
        let known: HashSet<_> = border.iter().collect();
        let mut stops = region_border(topology, faces, mesh.count(Domain::Edge));
        stops.retain(|corner| !known.contains(corner));
        for corner in stops {
            let ends = [corner, topology.next(corner)];
            let places = ends.map(|it| mesh.position(mesh.corner_vertex(it)));
            for (end, [from, to]) in ends.into_iter().zip([places, [places[1], places[0]]]) {
                let fan = fan_of[end as usize];
                if let Some([direction]) = inward.get(&fan).map(Vec::as_slice) {
                    ways.insert(fan, self.along(to - from, *direction));
                }
            }
        }
        ways
    }

    /// How far a vertex goes on an edge where the band stops, for a band of one meter.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge, from the vertex to its other end.
    /// * `inside` - Where the band goes, of length 1.
    fn along(&self, edge: Vec3, inside: Vec3) -> Vec3 {
        const LEAST: f32 = 0.2;
        let edge = edge.normalize_or_zero();
        let gained = edge.dot(inside);
        match self.is_even && gained > LEAST {
            true => edge / gained,
            false if gained > LEAST => edge,
            false => inside,
        }
    }

    /// Moves the vertices of the faces inside. Those of the border are made again there,
    /// for the old ones to stay. Returns the vertex of each fan.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `builder` - The new mesh, which already has the old vertices.
    /// * `topology` - The topology of `mesh`.
    /// * `corners` - The corners of the faces.
    /// * `fan_of` - The fan of each corner.
    /// * `ways` - Where each fan of the border goes, for a band of one meter.
    fn move_inside(
        &self,
        mesh: &EditMesh,
        builder: &mut MeshBuilder,
        topology: &Topology,
        corners: &[u32],
        fan_of: &[u32],
        ways: &HashMap<u32, Vec3>,
    ) -> HashMap<u32, u32> {
        let mut lift: HashMap<u32, Vec3> = HashMap::new();
        for corner in corners {
            let normal = mesh.face_normal(topology.corner_face(*corner));
            *lift.entry(fan_of[*corner as usize]).or_default() += normal;
        }
        let mut inside: HashMap<u32, u32> = HashMap::new();
        for corner in corners {
            let fan = fan_of[*corner as usize];
            if inside.contains_key(&fan) {
                continue;
            }
            let vertex = mesh.corner_vertex(*corner);
            let place = mesh.position(vertex) + lift[&fan].normalize_or_zero() * self.depth;
            let new = match ways.get(&fan) {
                Some(way) => {
                    let place = place + *way * self.thickness;
                    builder.vertex(place, Mix::copy(vertex))
                }
                None => {
                    builder.set_position(vertex, place);
                    vertex
                }
            };
            inside.insert(fan, new);
        }
        inside
    }
}

/// The mesh with its first faces selected as they were.
///
/// # Arguments
///
/// * `mesh` - The mesh, where new faces are the last ones.
/// * `faces` - Whether each of the first ones is selected.
fn with_faces(mesh: EditMesh, faces: &[bool]) -> EditMesh {
    let is_selected = |face| faces.get(face as usize) == Some(&true);
    let selection = Selection::of_faces(&mesh, is_selected);
    with_selection(mesh, &selection)
}

/// Gives a number to each corner, the same for those of a vertex whose faces are selected and
/// linked by edges.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `faces` - Whether each face is selected.
fn fans(mesh: &EditMesh, topology: &Topology, faces: &[bool]) -> Vec<u32> {
    let edges = 0..mesh.count(Domain::Edge) as u32;
    let links = edges.flat_map(|edge| {
        let sides = topology.edge_corners(edge).iter().copied();
        let mut sides = sides.filter(|corner| faces[topology.corner_face(*corner) as usize]);
        let first = sides.next();
        let pairs = sides.filter_map(move |other| Some([first?, other]));
        pairs.flat_map(|pair| {
            let [one, other] = pair.map(|corner| [corner, topology.next(corner)]);
            one.map(|corner| {
                let vertex = mesh.corner_vertex(corner);
                let is_same = mesh.corner_vertex(other[0]) == vertex;
                [corner, other[usize::from(!is_same)]]
            })
        })
    });
    groups(mesh.count(Domain::Corner), links)
}

/// The directions that go inside from the edges of the border, for each fan that has some.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `border` - The corners where the edges of the border start.
/// * `fan_of` - The fan of each corner.
fn inward(
    mesh: &EditMesh,
    topology: &Topology,
    border: &[u32],
    fan_of: &[u32],
) -> HashMap<u32, Vec<Vec3>> {
    let mut inward: HashMap<u32, Vec<Vec3>> = HashMap::new();
    for corner in border {
        let ends = [*corner, topology.next(*corner)];
        let [start, end] = ends.map(|it| mesh.position(mesh.corner_vertex(it)));
        let normal = mesh.face_normal(topology.corner_face(*corner));
        let direction = normal.cross(end - start).normalize_or_zero();
        for end in ends {
            let fan = fan_of[end as usize];
            inward.entry(fan).or_default().push(direction);
        }
    }
    inward
}

/// A move that goes one meter along each direction. It is never longer than five
/// meters: sides that almost touch each other would meet very far.
///
/// # Arguments
///
/// * `directions` - The directions, of length 1. There is at least one.
fn meeting(directions: &[Vec3]) -> Vec3 {
    const LONGEST: f32 = 5.0;
    let sum: Vec3 = directions.iter().sum();
    let average = sum.normalize_or_zero();
    let gained = directions.iter().map(|direction| direction.dot(average));
    let gained = gained.sum::<f32>() / directions.len() as f32;
    average / gained.max(1.0 / LONGEST)
}
