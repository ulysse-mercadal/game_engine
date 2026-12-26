//! Takes the faces of a mesh apart along its sharp edges.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{cut_edges, sharp_edges};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};
use std::f32::consts::PI;

#[derive(Default)]
struct EdgeSplitPlugin;

export_plugin!(EdgeSplitPlugin);

impl LogicPlugin for EdgeSplitPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("edge_split_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<EdgeSplit>(registrar);
    }
}

/// Takes the faces of a mesh apart where it turns, or along the edges that the user marked as sharp.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.edge_split")]
pub struct EdgeSplit {
    /// Cuts the edges where the surface turns more than this, in radians, and those with more than two faces. None is cut for that without it.
    pub angle: Option<f32>,
    /// Cuts the edges that are marked as sharp.
    pub cuts_sharp: bool,
}

impl Default for EdgeSplit {
    fn default() -> Self {
        Self {
            angle: Some(PI / 6.0),
            cuts_sharp: true,
        }
    }
}

impl Modifier for EdgeSplit {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let mut is_cut = match self.angle {
            Some(angle) => turning_edges(mesh, angle),
            None => vec![false; mesh.count(Domain::Edge)],
        };
        let sharp = mesh.values::<bool>(Domain::Edge, names::SHARP);
        let sharp = sharp.filter(|_| self.cuts_sharp).into_iter().flatten();
        for (is_cut, is_sharp) in is_cut.iter_mut().zip(sharp) {
            *is_cut |= is_sharp;
        }
        match is_cut.contains(&true) {
            true => Ok(cut_edges(mesh, &is_cut)),
            false => Ok(mesh.clone()),
        }
    }
}

/// The edges where the surface turns more than an angle, or where more than two faces meet.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `angle` - The angle, in radians.
fn turning_edges(mesh: &EditMesh, angle: f32) -> Vec<bool> {
    let topology = Topology::new(mesh);
    let edges = (0..).zip(sharp_edges(mesh, angle));
    let is_cut = edges.map(|(edge, turns)| turns || topology.edge_corners(edge).len() > 2);
    is_cut.collect()
}
