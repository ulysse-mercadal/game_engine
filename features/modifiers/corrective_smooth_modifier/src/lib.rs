//! Smooths what other modifiers broke, and keeps the details.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{group_weights, smooth, smooth_turns};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct CorrectiveSmoothPlugin;

export_plugin!(CorrectiveSmoothPlugin);

impl LogicPlugin for CorrectiveSmoothPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("corrective_smooth_modifier", env!("CARGO_PKG_VERSION"))
            .depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<CorrectiveSmooth>(registrar);
    }
}

/// Smooths what the modifiers before broke, such as the folds of an elbow, and keeps the details of the
/// mesh that the user edits.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.corrective_smooth")]
pub struct CorrectiveSmooth {
    /// How far each vertex goes at once, from 0 to 1.
    pub factor: f32,
    /// How many times it is done.
    pub repeat: u32,
    /// Leaves the borders of a mesh that is not closed.
    pub keeps_borders: bool,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is
    /// empty or does not exist.
    pub group: String,
}

/// More steps than this do not change much.
const MOST_STEPS: u32 = 1000;

impl Default for CorrectiveSmooth {
    fn default() -> Self {
        Self {
            factor: 0.5,
            repeat: 5,
            keeps_borders: true,
            group: String::new(),
        }
    }
}

impl Modifier for CorrectiveSmooth {
    /// Both the mesh and the one that is edited are smoothed. What the second one loses is its details:
    /// they are put back on the first one, turned as the surface did.
    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let details = places.rest(mesh)?;
        let topology = Topology::new(mesh);
        let is_border = |edge: &u32| topology.edge_corners(*edge).len() == 1;
        let amount = |vertex| {
            let is_held = self.keeps_borders && topology.vertex_edges(vertex).iter().any(is_border);
            if is_held {
                0.0
            } else {
                self.factor.clamp(0.0, 1.0)
            }
        };
        let smoothed = |mesh: &EditMesh| {
            let mut smoothed = mesh.clone();
            smooth(&mut smoothed, amount, self.repeat.min(MOST_STEPS));
            smoothed
        };
        let mut edited = mesh.clone();
        edited.positions_mut().copy_from_slice(details);
        let rough = [&edited, mesh];
        let [rest, now] = rough.map(smoothed);
        let turns = smooth_turns([&rest, &now], rough, &topology);
        let weights = group_weights(mesh, &self.group);
        let mut corrected = mesh.clone();
        let vertices = (0..mesh.count(Domain::Vertex) as u32).zip(corrected.positions_mut());
        for (vertex, position) in vertices {
            let detail = details[vertex as usize] - rest.position(vertex);
            let turned = turns[vertex as usize] * detail;
            let end = now.position(vertex) + turned;
            *position = position.lerp(end, weights[vertex as usize]);
        }
        Ok(corrected)
    }
}
