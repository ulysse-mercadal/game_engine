//! Bends meshes along with bones, on the graphics card, and plays the clips that move them.

mod bend;
mod clips;
mod gpu;

use engine_api::ecs::{Phase, SystemConfig};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use scene_render_types::MeshDeformers;
use skeleton_types::{Binding, Bone, ClipPlayer, Rest, Skin};

#[derive(Default)]
struct SkeletonPlugin;

export_plugin!(SkeletonPlugin);

impl LogicPlugin for SkeletonPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("skeleton", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<Bone>();
        registrar.component::<Skin>();
        registrar.component::<Binding>();
        registrar.component::<Rest>();
        registrar.component::<ClipPlayer>();
        registrar.provide::<MeshDeformers>(Box::new(bend::BendMeshes));
        registrar.system(Phase::Animation, clips::preview());
        let play = SystemConfig::from(clips::play());
        registrar.system(Phase::Animation, play.only_in_game());
    }
}
