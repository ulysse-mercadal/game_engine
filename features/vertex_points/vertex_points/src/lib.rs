//! Moves the objects that stay on the vertices of a mesh.

use engine_api::ecs::{Access, ChildOf, Entity, FnSystem, Phase, SystemContext};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use modeling_types::ModifiedMeshes;
use scene_types::Transform;
use vertex_points_types::VertexPoint;

#[derive(Default)]
struct VertexPoints;

export_plugin!(VertexPoints);

impl LogicPlugin for VertexPoints {
    fn manifest(&self) -> Manifest {
        Manifest::new("vertex_points", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<VertexPoint>();
        registrar.shared_resource::<ModifiedMeshes>();
        let access = Access::new()
            .read_resource::<ModifiedMeshes>()
            .query::<(Entity, &VertexPoint, &ChildOf)>()
            .query::<&mut Transform>();
        registrar.system(
            Phase::Update,
            FnSystem::new("vertex_points.follow", access, follow),
        );
    }
}

/// Puts each point where its vertices are.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn follow(ctx: &mut SystemContext<'_>) {
    let Some(meshes) = ctx.resource::<ModifiedMeshes>() else {
        return;
    };
    let points = ctx.query::<(Entity, &VertexPoint, &ChildOf)>();
    let mut transforms = ctx.query::<&mut Transform>();
    for (entity, point, parent) in points.iter() {
        let place = meshes
            .0
            .get(&parent.0)
            .and_then(|modified| point.place(&modified.mesh));
        let place = place.zip(transforms.get_mut(entity));
        if let Some((place, mut transform)) = place {
            transform.set_if_neq(Transform {
                scale: transform.scale,
                ..place
            });
        }
    }
}
