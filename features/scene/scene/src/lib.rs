//! Computes where things are, and hands meshes and the camera over to the renderer.

mod background;
mod camera;
mod compressor;
mod images;
mod lightener;
mod meshes;
mod mipmaps;
mod objects;
mod occlusion;
mod transforms;
mod uploads;

use engine_api::ecs::{ChildOf, Inactive, Phase};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use render_api::Extractors;
use scene_types::{
    Camera, DrawnMeshes, GlobalTransform, Hidden, Layer, MeshInstance, Previewed, Transform,
};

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
        registrar.component::<Inactive>();
        registrar.component::<Hidden>();
        registrar.component::<Layer>();
        registrar.component::<Camera>();
        registrar.component::<MeshInstance>();
        registrar.component::<DrawnMeshes>();
        registrar.component::<Transform>();
        registrar.component::<Previewed>();
        registrar.system(Phase::Transform, transforms::system());
        registrar.provide::<Extractors>(Box::new(camera::ExtractView));
        registrar.provide::<Extractors>(Box::new(meshes::ExtractMeshes));
    }
}
