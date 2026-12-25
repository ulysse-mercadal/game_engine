//! Cuts edges or corners, to make them round.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{BevelTarget, bevel};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct BevelPlugin;

export_plugin!(BevelPlugin);

impl LogicPlugin for BevelPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("bevel_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Bevel>(registrar);
    }
}

/// Replaces edges, or vertices, by new faces.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.bevel")]
pub struct Bevel {
    /// What is replaced.
    pub target: Target,
    /// How far the cut goes from the old place, in meters.
    pub width: f32,
    /// How many faces there are across the cut.
    pub segments: u32,
    /// 0.5 is round, 0.25 flat.
    pub profile: f32,
    /// Which ones are cut.
    pub limit: Limit,
    /// With [`Limit::Angle`], edges where faces turn less than this stay. In radians.
    pub angle: f32,
    /// Stops before faces go over each other.
    pub clamps: bool,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    Vertices,
    #[default]
    Edges,
}

/// What is cut.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Limit {
    Everything,
    #[default]
    Angle,
    /// As much as the bevel weight of each edge says.
    Weight,
}

impl Default for Bevel {
    fn default() -> Self {
        Self {
            target: Target::Edges,
            width: 0.1,
            segments: 1,
            profile: 0.5,
            limit: Limit::Angle,
            angle: 30_f32.to_radians(),
            clamps: true,
        }
    }
}

impl Modifier for Bevel {
    /// A vertex follows the edge around it that is cut the most.
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let settings = mesh_tools_types::Bevel {
            target: match self.target {
                Target::Vertices => BevelTarget::Vertices,
                Target::Edges => BevelTarget::Edges,
            },
            width: self.width,
            segments: self.segments.clamp(1, 100),
            profile: self.profile,
            is_clamped: self.clamps,
        };
        let edges = self.edge_weights(mesh);
        if self.target == Target::Edges {
            return cut(mesh, &settings, |edge| edges[edge as usize]);
        }
        let mut vertices = vec![0.0_f32; mesh.count(Domain::Vertex)];
        for (ends, weight) in mesh.edges().iter().zip(edges) {
            for end in ends {
                let vertex = &mut vertices[*end as usize];
                *vertex = vertex.max(weight);
            }
        }
        cut(mesh, &settings, |vertex| vertices[vertex as usize])
    }
}

/// Replaces edges or vertices by new faces.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `settings` - The settings.
/// * `weight` - Gives for each edge, or each vertex, the part of the width that it gets.
fn cut(
    mesh: &EditMesh,
    settings: &mesh_tools_types::Bevel,
    weight: impl Fn(u32) -> f32,
) -> Result<EditMesh, ModifierError> {
    let beveled = bevel(mesh, settings, weight);
    beveled
        .map(|it| it.mesh)
        .ok_or_else(ModifierError::too_large)
}

impl Bevel {
    /// The part of the width that each edge gets.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn edge_weights(&self, mesh: &EditMesh) -> Vec<f32> {
        let edges = 0..mesh.count(Domain::Edge) as u32;
        match self.limit {
            Limit::Everything => edges.map(|_| 1.0).collect(),
            Limit::Weight => edges
                .map(|edge| mesh.value(Domain::Edge, names::BEVEL_WEIGHT, edge))
                .collect(),
            Limit::Angle => {
                let topology = Topology::new(mesh);
                let normals = 0..mesh.count(Domain::Face) as u32;
                let normals: Vec<_> = normals.map(|face| mesh.face_normal(face)).collect();
                let turns = |edge| {
                    let mut faces = topology.edge_faces(edge).map(|face| normals[face as usize]);
                    match (faces.next(), faces.next()) {
                        (Some(a), Some(b)) => a.angle_between(b) >= self.angle,
                        _ => false,
                    }
                };
                edges.map(|edge| f32::from(turns(edge))).collect()
            }
        }
    }
}
