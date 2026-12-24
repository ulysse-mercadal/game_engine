//! Parent plugin: keeps one entity per kind of shape and counts its frames.

use engine_api::ecs::{Access, FnSystem, Phase, SystemContext};
use engine_api::{Extensions, LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use fixture_shapes_types::{Shape, ShapeKinds};

#[derive(Default)]
struct ShapesPlugin;

export_plugin!(ShapesPlugin);

impl LogicPlugin for ShapesPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("fixture.shapes", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<Shape>();
        let access = Access::new()
            .query::<&mut Shape>()
            .read_resource::<Extensions>();
        registrar.system(
            Phase::Update,
            FnSystem::new("fixture.shapes.update", access, update_shapes),
        );
    }
}

fn update_shapes(ctx: &mut SystemContext<'_>) {
    let mut shapes = ctx.query::<&mut Shape>();
    let mut known = Vec::new();
    for mut shape in &mut shapes {
        shape.frames += 1;
        known.push(shape.name.clone());
    }

    let extensions = ctx.resource::<Extensions>();
    let kinds = extensions
        .iter()
        .flat_map(|extensions| extensions.get::<ShapeKinds>());
    for kind in kinds {
        if !known.iter().any(|name| name == kind.name()) {
            ctx.deferred().spawn(Shape {
                name: kind.name().to_owned(),
                ..Shape::default()
            });
        }
    }
}
