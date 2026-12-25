//! Parent plugin: keeps one entity per kind of shape and counts its frames.

use engine_api::ecs::{Access, FnSystem, Phase, Resource, SystemContext};
use engine_api::{Extensions, LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use fixture_shapes_types::{Shape, ShapeKinds};

/// Only used by this plugin. Its second version has another layout, which its
/// own definition does not show.
#[derive(Resource)]
#[resource(id = "fixture.cache")]
struct Cache {
    content: Content,
}

#[cfg(not(second_version))]
struct Content {
    lines: [usize; 3],
}

#[cfg(not(second_version))]
impl Content {
    fn new() -> Self {
        Self { lines: [7; 3] }
    }
}

#[cfg(second_version)]
struct Content {
    lines: Vec<String>,
}

#[cfg(second_version)]
impl Content {
    fn new() -> Self {
        Self {
            lines: vec!["seven".to_owned()],
        }
    }
}

#[derive(Default)]
struct ShapesPlugin;

export_plugin!(ShapesPlugin);

impl LogicPlugin for ShapesPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("fixture.shapes", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<Shape>();
        registrar.extension_point::<ShapeKinds>();
        registrar.late_resource::<Cache>();
        let access = Access::new()
            .write_resource::<Cache>()
            .query::<&mut Shape>()
            .read_resource::<Extensions>();
        registrar.system(
            Phase::Update,
            FnSystem::new("fixture.shapes.update", access, update_shapes),
        );
    }
}

/// Counts the frames of the shapes, and adds those that the plugins bring.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn update_shapes(ctx: &mut SystemContext<'_>) {
    update_cache(ctx);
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
    for name in kinds.filter_map(|kind| kind.call(|kind| kind.name().to_owned())) {
        if !known.contains(&name) {
            ctx.deferred().spawn(Shape {
                name,
                ..Shape::default()
            });
        }
    }
}

/// Reads what the last frame left. A value left by the other version of the plugin
/// would crash.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn update_cache(ctx: &mut SystemContext<'_>) {
    if let Some(cache) = ctx.resource_mut::<Cache>() {
        let text: String = cache
            .content
            .lines
            .iter()
            .map(ToString::to_string)
            .collect();
        assert!(["777", "seven"].contains(&text.as_str()));
        return;
    }
    ctx.deferred().run(|world| {
        world.insert_resource(Cache {
            content: Content::new(),
        });
    });
}
