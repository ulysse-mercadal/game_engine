//! Reads the meshes that can be edited, applies the modifiers of the objects that have them, and
//! gives the result to the renderer. Other plugins bring the modifiers.

mod files;
mod needed;
mod shapes;

use edit_mesh_types::EditableMesh;
use engine_api::ecs::{Access, ChildOf, FnSystem, Phase};
use engine_api::{Assets, Extensions, LogicPlugin, LogicRegistrar, Manifest, Tasks, export_plugin};
use files::Reading;
use modeling_types::{
    MeshChecks, MeshFiles, MeshInEdit, MeshInSculpt, ModifiedMeshes, ModifierFiles, Modifiers,
    Operations, StackedModifier, WeightSources,
};
use scene_types::{DrawnMeshes, GlobalTransform};
use shapes::Shapes;

#[derive(Default)]
struct ModelingPlugin;

export_plugin!(ModelingPlugin);

impl LogicPlugin for ModelingPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("modeling", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    /// The system that applies the modifiers needs the whole world: the components that
    /// they read are not known here.
    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<EditableMesh>();
        registrar.component::<StackedModifier>();
        registrar.component::<DrawnMeshes>();
        registrar.component::<GlobalTransform>();
        registrar.component::<ChildOf>();
        registrar.extension_point::<Modifiers>();
        registrar.extension_point::<Operations>();
        registrar.extension_point::<MeshChecks>();
        registrar.extension_point::<WeightSources>();
        registrar.resource(MeshFiles::default());
        registrar.resource(ModifiedMeshes::default());
        registrar.resource(ModifierFiles::default());
        registrar.resource(MeshInEdit::default());
        registrar.resource(MeshInSculpt::default());
        registrar.resource(Reading::default());
        registrar.resource(Shapes::default());
        registrar.shared_resource::<Assets>();
        registrar.shared_resource::<Tasks>();
        registrar.shared_resource::<Extensions>();
        let system = FnSystem::new("modeling.shapes", Access::new(), |ctx| {
            ctx.deferred().run(|world| {
                files::follow(world);
                shapes::follow(world);
            });
        });
        registrar.system(Phase::Update, system);
    }
}
