//! Child plugin: brings a kind of shape. Its second version is broken.

use engine_api::ecs::{Access, FnSystem, Phase};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use fixture_shapes_types::{ShapeKind, ShapeKinds};

#[derive(Default)]
struct CirclePlugin;

export_plugin!(CirclePlugin);

struct Circle;

impl ShapeKind for Circle {
    #[cfg(second_version)]
    fn area(&self) -> f64 {
        std::f64::consts::PI
    }

    fn name(&self) -> &str {
        "circle"
    }
}

impl LogicPlugin for CirclePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("fixture.circle", env!("CARGO_PKG_VERSION")).depends_on("fixture.shapes")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<ShapeKinds>(Box::new(Circle));
        registrar.system(
            Phase::Update,
            FnSystem::new("fixture.circle.update", Access::new(), |_| {
                if cfg!(second_version) {
                    panic!("circles are broken");
                }
            }),
        );
    }
}
