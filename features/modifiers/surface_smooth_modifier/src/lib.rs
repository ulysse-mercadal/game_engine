//! Smooths a surface without making it smaller.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::{DVec3, Vec3};
use mesh_tools_types::{Surface, group_weights, in_parallel, vertex_areas};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct SurfaceSmoothPlugin;

export_plugin!(SurfaceSmoothPlugin);

impl LogicPlugin for SurfaceSmoothPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("surface_smooth_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<SurfaceSmooth>(registrar);
    }
}

/// Removes the bumps of a surface, whatever the size of its faces, and keeps its volume.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.surface_smooth")]
pub struct SurfaceSmooth {
    /// How large the bumps that go away are, compared to the faces.
    pub strength: f32,
    /// The same for the vertices on the border of a mesh that is not closed.
    pub border_strength: f32,
    /// How many times it is done.
    pub repeat: u32,
    /// Whether the vertices can move along each axis of the object.
    pub axes: [bool; 3],
    /// Makes the mesh as large as before. Only for a closed one.
    pub keeps_volume: bool,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is
    /// empty or does not exist.
    pub group: String,
}

/// More steps than this do not change much.
const MOST_STEPS: u32 = 100;

impl Default for SurfaceSmooth {
    fn default() -> Self {
        Self {
            strength: 1.0,
            border_strength: 0.0,
            repeat: 1,
            axes: [true; 3],
            keeps_volume: true,
            group: String::new(),
        }
    }
}

impl Modifier for SurfaceSmooth {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let topology = Topology::new(mesh);
        let is_open = open_vertices(mesh, &topology);
        let weights = group_weights(mesh, &self.group);
        let strengths = weights.iter().zip(&is_open).map(|(weight, is_open)| {
            let strength = if *is_open {
                self.border_strength
            } else {
                self.strength
            };
            strength.max(0.0) * weight
        });
        let strengths: Vec<_> = strengths.collect();
        let before = volume(mesh);
        let keeps_volume = self.keeps_volume && !is_open.contains(&true);
        let surface = Surface::new(mesh, mesh.positions());
        let mut smoothed = mesh.clone();
        for _ in 0..self.repeat.min(MOST_STEPS) {
            smooth(&mut smoothed, &surface, &strengths);
            if keeps_volume {
                grow(&mut smoothed, before, &weights);
            }
        }
        for (new, old) in smoothed.positions_mut().iter_mut().zip(mesh.positions()) {
            for axis in (0..3).filter(|axis| !self.axes[*axis]) {
                new[axis] = old[axis];
            }
        }
        Ok(smoothed)
    }
}

/// Whether each vertex is on the border of the surface, or has no face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
fn open_vertices(mesh: &EditMesh, topology: &Topology) -> Vec<bool> {
    let vertices = 0..mesh.count(Domain::Vertex) as u32;
    let is_open = |vertex| {
        let edges = topology.vertex_edges(vertex);
        let mut sides = edges.iter().map(|edge| topology.edge_corners(*edge).len());
        edges.is_empty() || sides.any(|sides| sides < 2)
    };
    vertices.map(is_open).collect()
}

/// Lets every bump spread on the surface around it for a while, as heat does. Heat goes as well from a vertex
/// to another as in the first shape, as Kazhdan and others do in "Can mean-curvature flow be made
/// non-singular?": thin parts would become needles otherwise.
///
/// # Arguments
///
/// * `mesh` - The mesh to change.
/// * `surface` - The one that it had first.
/// * `strengths` - The one of each vertex.
fn smooth(mesh: &mut EditMesh, surface: &Surface, strengths: &[f32]) {
    const LEAST: f64 = 1e-6;
    let areas = vertex_areas(mesh);
    let average = areas.iter().sum::<f64>() / areas.len().max(1) as f64;
    let pulls = areas.iter().zip(strengths);
    let pulls = pulls.map(|(area, strength)| {
        area / average.max(f64::MIN_POSITIVE) / f64::from(*strength).max(LEAST)
    });
    let pulls: Vec<_> = pulls.collect();
    let is_held = |vertex: usize| f64::from(strengths[vertex]) < LEAST;
    let axes = in_parallel(3, |axis| {
        let old = mesh.positions().iter().map(|it| f64::from(it[axis]));
        let old: Vec<_> = old.collect();
        let gained = old.iter().zip(&pulls).map(|(old, pull)| old * pull);
        surface.solve(&pulls, &gained.collect::<Vec<_>>(), old, is_held)
    });
    for (vertex, position) in mesh.positions_mut().iter_mut().enumerate() {
        *position = Vec3::from_array([0, 1, 2].map(|axis| axes[axis][vertex] as f32));
    }
}

/// Gives back its volume to a mesh: every part of the surface goes as far out. Making the whole mesh larger
/// would stretch the thin parts more and more.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `before` - The volume to have.
/// * `weights` - How much each vertex can move.
fn grow(mesh: &mut EditMesh, before: f64, weights: &[f32]) {
    /// The volume is not a straight line of the distance, so a few steps are needed.
    const MOST_STEPS: u32 = 20;
    /// How close to the volume is enough, compared to it.
    const PRECISION: f64 = 1e-5;
    for _ in 0..MOST_STEPS {
        let missing = before - volume(mesh);
        if missing.abs() <= before.abs() * PRECISION {
            return;
        }
        let gains = gains(mesh);
        let all = gains.iter().zip(weights);
        let all: f64 = all
            .map(|(it, weight)| it.length() * f64::from(*weight))
            .sum();
        let distance = missing / all;
        if !distance.is_finite() {
            return;
        }
        let vertices = mesh.positions_mut().iter_mut().zip(gains);
        for ((position, gain), weight) in vertices.zip(weights) {
            let way = gain.normalize_or_zero() * distance;
            *position += way.as_vec3() * *weight;
        }
    }
}

/// Where each vertex has to go for the volume to grow, and about how fast it does. The corners of a face
/// count the same, however it is cut in triangles.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn gains(mesh: &EditMesh) -> Vec<DVec3> {
    let mut gains = vec![DVec3::ZERO; mesh.positions().len()];
    for (index, face) in (0..).zip(mesh.faces()) {
        let gain = mesh.face_area_normal(index).as_dvec3() / 2.0 / face.len() as f64;
        face.vertices()
            .for_each(|vertex| gains[vertex as usize] += gain);
    }
    gains
}

/// The volume that a closed mesh has inside, negative if its faces look inside.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn volume(mesh: &EditMesh) -> f64 {
    let from = mesh
        .positions()
        .first()
        .copied()
        .unwrap_or_default()
        .as_dvec3();
    let faces = 0..mesh.count(Domain::Face) as u32;
    let volumes = faces.flat_map(|face| {
        let vertices: Vec<_> = mesh.face(face).vertices().collect();
        let triangles = mesh.face_triangles(face).into_iter();
        let triangles = triangles.map(|corners| {
            let [a, b, c] = corners.map(|corner| mesh.position(vertices[corner]).as_dvec3() - from);
            a.dot(b.cross(c)) / 6.0
        });
        triangles.collect::<Vec<_>>()
    });
    volumes.sum()
}
