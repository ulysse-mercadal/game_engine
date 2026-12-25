//! Makes bones pull the meshes that the user can edit: groups of vertices follow the bones that
//! have the same name.

mod influences;
mod source;

use engine_api::ecs::{FnSystem, Phase, SystemConfig};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use influences::Known;
use modeling_types::WeightSources;

#[derive(Default)]
struct RigPlugin;

export_plugin!(RigPlugin);

impl LogicPlugin for RigPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("rig", env!("CARGO_PKG_VERSION"))
            .depends_on("modeling")
            .depends_on("skeleton")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<WeightSources>(Box::new(source::BoneWeights));
        let mut known = Known::default();
        let system = FnSystem::new("rig.influences", influences::access(), move |ctx| {
            known.follow(ctx);
        });
        registrar.system(
            Phase::Update,
            SystemConfig::from(system).after("modeling.shapes"),
        );
    }
}
