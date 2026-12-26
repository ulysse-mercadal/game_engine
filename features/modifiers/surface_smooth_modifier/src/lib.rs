//! Smooths a surface without making it smaller.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use mesh_tools_types::{Surface, group_weights, in_parallel};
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
        let mut smoothed = mesh.clone();
        for _ in 0..self.repeat.min(MOST_STEPS) {
            smooth(&mut smoothed, &strengths);
        }
        if self.keeps_volume && !is_open.contains(&true) {
            grow(&mut smoothed, before, &weights);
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

/// Lets every bump spread on the surface around it for a while, as heat does.
///
/// # Arguments
///
/// * `mesh` - The mesh to change.
/// * `strengths` - The one of each vertex.
fn smooth(mesh: &mut EditMesh, strengths: &[f32]) {
    const LEAST: f64 = 1e-6;
    let surface = Surface::new(mesh, mesh.positions());
    let areas = surface.areas();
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

/// Gives back its volume to a mesh, from its middle.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `before` - The volume to have.
/// * `weights` - How much each vertex can move.
fn grow(mesh: &mut EditMesh, before: f64, weights: &[f32]) {
    let ratio = (before / volume(mesh)).cbrt() as f32;
    if !ratio.is_finite() || ratio <= 0.0 {
        return;
    }
    let count = mesh.positions().len().max(1) as f32;
    let center = mesh.positions().iter().sum::<Vec3>() / count;
    for (position, weight) in mesh.positions_mut().iter_mut().zip(weights) {
        *position += (*position - center) * (ratio - 1.0) * weight;
    }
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
