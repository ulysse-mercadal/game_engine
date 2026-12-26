//! What the user can look for in a mesh before they use it: faces that hang, thin walls, faces that cross or
//! are not flat, and others.

mod bent;
mod crossings;
mod facing;
mod groups;
mod overhangs;
mod sharp;
mod thin;

pub use bent::BentFaces;
pub use crossings::Crossings;
pub use facing::InwardFaces;
pub use groups::GroupWeights;
pub use overhangs::{Axis, Overhangs};
pub use sharp::SharpEdges;
pub use thin::ThinWalls;

use edit_mesh_types::EditMesh;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use modeling_types::provide_check;

#[derive(Default)]
struct MeshChecksPlugin;

export_plugin!(MeshChecksPlugin);

impl LogicPlugin for MeshChecksPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("mesh_checks", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_check::<Overhangs>(registrar);
        provide_check::<ThinWalls>(registrar);
        provide_check::<Crossings>(registrar);
        provide_check::<BentFaces>(registrar);
        provide_check::<SharpEdges>(registrar);
        provide_check::<InwardFaces>(registrar);
        provide_check::<GroupWeights>(registrar);
    }
}

/// How far an angle can be past a limit and still be at it, in degrees: it is rounded, and not in the same way
/// once the mesh turns.
const MARGIN: f32 = 0.01;

/// How wrong something is, from almost 0 to 1. 0 if it is not past a limit.
///
/// # Arguments
///
/// * `value` - What was measured.
/// * `limit` - Where it starts to be wrong.
/// * `worst` - Where it cannot be worse.
fn badness(value: f32, limit: f32, worst: f32) -> f32 {
    const LEAST: f32 = 0.05;
    let share = match worst > limit {
        true => (value - limit) / (worst - limit),
        false => 1.0,
    };
    match value > limit {
        true => LEAST + (1.0 - LEAST) * share.min(1.0),
        false => 0.0,
    }
}

/// The length below which two places of a mesh are the same, since numbers are rounded. In meters.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn precision(mesh: &EditMesh) -> f32 {
    const SHARE: f32 = 3e-6;
    let sizes = mesh.positions().iter().map(|it| it.abs().max_element());
    sizes.fold(0.0, f32::max) * SHARE
}
