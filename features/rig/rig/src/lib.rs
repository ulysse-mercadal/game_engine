//! Makes bones pull the meshes that the user can edit: groups of vertices follow the bones that
//! have the same name.

mod influences;
mod source;

use engine_api::ecs::{Access, FnSystem, Phase, SystemConfig};
use engine_api::{Assets, LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use influences::Known;
use modeling_types::{ModifiedMeshes, WeightSources};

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
        let access = Access::new()
            .read_resource::<ModifiedMeshes>()
            .write_resource::<Assets>();
        let mut known = Known::default();
        let system = FnSystem::new("rig.influences", access, move |ctx| {
            let modified = ctx.resource::<ModifiedMeshes>();
            let assets = ctx.resource_mut::<Assets>();
            if let (Some(modified), Some(mut assets)) = (modified, assets) {
                known.follow(&modified, &mut assets);
            }
        });
        registrar.system(
            Phase::Update,
            SystemConfig::from(system).after("modeling.shapes"),
        );
    }
}
