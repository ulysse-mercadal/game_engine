//! Computes where things are, and hands meshes and the camera over to the renderer.

mod camera;
mod meshes;
mod transforms;

use engine_api::ecs::{ChildOf, Lifecycle, Phase};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use render_api::Extractors;
use scene_types::{Camera, GlobalTransform, MeshInstance, Transform};

#[derive(Default)]
struct ScenePlugin;

export_plugin!(ScenePlugin);

impl LogicPlugin for ScenePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("scene", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<GlobalTransform>();
        registrar.component::<ChildOf>();
        registrar.component::<Camera>();
        registrar.component::<MeshInstance>();
        registrar.observe::<Transform>(Lifecycle::Added, transforms::add_global);
        registrar.system(Phase::Transform, transforms::system());
        registrar.provide::<Extractors>(Box::new(camera::ExtractView));
        registrar.provide::<Extractors>(Box::new(meshes::ExtractMeshes));
    }
}
