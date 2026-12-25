//! Loads real plugin libraries, rebuilds them while the engine runs, and checks
//! that the new code takes over without losing data.
//!
//! The build is separate from the directory the engine looks at, which lets the
//! test deliver only some of the libraries, as a build that fails halfway does.
//!
//! Usage: `plugin_reload <library directory> <build command>...`

mod build;

use build::Build;
use engine::{Engine, PluginError, PluginState};
use engine_api::Extensions;
use engine_api::ecs::{Entity, Value};
use plugin_host::{HostError, PluginHost, Reload};
use render_api::{Extractors, Pipeline, PipelineError, RenderNodes};
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_millis(16);
const CIRCLE: &str = "fixture_circle";
const SHAPES: &str = "fixture_shapes";
const RENAMED: &str = "fixture_renamed";
/// The id of each one is the name of its crate.
const ENGINE_PLUGINS: &[&str] = &[
    "scene",
    "light",
    "forward",
    "shader_pass",
    "import",
    "gltf_import",
];

/// Only there to link `render_api`, which the plugins look for among the libraries of the
/// program.
#[used]
static USES_RENDER_API: fn(&str) -> Result<Pipeline, PipelineError> = Pipeline::from_text;

fn main() {
    let build = Build::from_arguments();
    let mut test = Test {
        host: PluginHost::new(build.delivered()).expect("the directory is writable"),
        engine: Engine::default(),
        build,
    };
    test.refuses_libraries_it_cannot_run();
    let shape = test.loads_plugins_in_any_order();
    test.build.run(true);
    test.keeps_running_after_a_partial_build(shape);
    test.swaps_rebuilt_plugins(shape);
    test.stops_a_broken_plugin(shape);
    test.build.run(false);
    test.recovers_from_a_broken_plugin(shape);
    test.refuses_two_libraries_with_the_same_id();
    test.forgets_unloaded_plugins();
    test.loads_the_plugins_of_the_engine();
    println!("plugin reload works");
}

struct Test {
    build: Build,
    host: PluginHost<Engine>,
    engine: Engine,
}

impl Test {
    fn refuses_libraries_it_cannot_run(&mut self) {
        self.build.deliver(&["fixture_other_build", "engine_api"]);
        let other_build = self.load("fixture_other_build");
        assert!(matches!(other_build, Err(HostError::IncompatibleBuild(_))));
        let not_a_plugin = self.load("engine_api");
        assert!(matches!(not_a_plugin, Err(HostError::Load { .. })));
        assert_eq!(self.engine.plugins().count(), 0);
        for name in ["fixture_other_build", "engine_api"] {
            self.host.unload(&mut self.engine, name);
        }
    }

    /// Loads the plugins, the child before its parent. Returns the entity spawned for
    /// the shape that the child brings.
    ///
    ///
    /// A third plugin is loaded before its library is delivered, and starts once it is.
    fn loads_plugins_in_any_order(&mut self) -> Entity {
        self.build.deliver(&[CIRCLE, SHAPES]);
        for name in [CIRCLE, SHAPES] {
            self.load(name).expect("the plugin loads");
        }
        self.assert_active(&["fixture.shapes", "fixture.circle"]);

        assert!(matches!(self.load(RENAMED), Err(HostError::Io { .. })));
        self.build.deliver(&[RENAMED]);
        self.assert_reloads(&[RENAMED]);
        self.assert_active(&["fixture.old_name"]);

        self.run_frames(3);
        let entities: Vec<_> = self.engine.world().entities().collect();
        let [shape] = entities[..] else {
            panic!("expected a single shape, got {entities:?}");
        };
        assert_eq!(self.read(shape, "name"), "circle");
        assert_eq!(self.read(shape, "frames"), 2);
        shape
    }

    /// The parent is rebuilt but not its child, which shares a component and a
    /// trait with it.
    ///
    /// # Arguments
    ///
    /// * `shape` - The entity of the shape.
    fn keeps_running_after_a_partial_build(&mut self, shape: Entity) {
        self.build.deliver(&[SHAPES]);
        let errors = self.reload().errors;
        let mismatch = matches!(
            errors[..],
            [HostError::Plugin(PluginError::Mismatch { .. })]
        );
        assert!(mismatch, "{errors:?}");
        self.run_frames(1);
        assert_eq!(self.read(shape, "frames"), 3);

        self.build.deliver_garbage(CIRCLE);
        let errors = self.reload().errors;
        assert!(matches!(errors[..], [HostError::Load { .. }]), "{errors:?}");
        self.run_frames(1);
        self.assert_active(&["fixture.shapes", "fixture.circle"]);
        assert_eq!(self.read(shape, "frames"), 4);
    }

    /// The second version changes the layout of `Shape`.
    ///
    /// # Arguments
    ///
    /// * `shape` - The entity of the shape.
    fn swaps_rebuilt_plugins(&mut self, shape: Entity) {
        self.build.deliver(&[CIRCLE, RENAMED]);
        let start = Instant::now();
        self.assert_reloads(&[CIRCLE, SHAPES, RENAMED]);
        println!("reload took {:?}", start.elapsed());

        self.assert_active(&["fixture.shapes", "fixture.circle", "fixture.new_name"]);
        assert_eq!(self.engine.plugin_state("fixture.old_name"), None);
        assert_eq!(self.read(shape, "frames"), 4);
        assert_eq!(self.read(shape, "area"), 0.0);
        self.assert_reloads(&[]);
    }

    /// The second version of the child panics, from its own library.
    ///
    /// # Arguments
    ///
    /// * `shape` - The entity of the shape.
    fn stops_a_broken_plugin(&mut self, shape: Entity) {
        self.run_frames(1);
        self.assert_active(&["fixture.shapes"]);
        let state = self.engine.plugin_state("fixture.circle");
        let Some(PluginState::Failed(reason)) = state else {
            panic!("the broken plugin should be stopped, it is {state:?}");
        };
        assert!(reason.contains("circles are broken"), "{reason}");
        assert_eq!(self.read(shape, "frames"), 5);
    }

    /// The first version comes back, and the shape goes on.
    ///
    /// # Arguments
    ///
    /// * `shape` - The entity of the shape.
    fn recovers_from_a_broken_plugin(&mut self, shape: Entity) {
        self.build.deliver(&[CIRCLE, SHAPES]);
        self.assert_reloads(&[CIRCLE, SHAPES]);
        self.run_frames(1);
        self.assert_active(&["fixture.shapes", "fixture.circle"]);
        assert_eq!(self.read(shape, "frames"), 6);
        assert_eq!(self.engine.world().entity_count(), 1);
    }

    /// As when someone copies a plugin and forgets to change its id.
    fn refuses_two_libraries_with_the_same_id(&mut self) {
        self.build.deliver(&["fixture_circle_copy"]);
        let copy = self.load("fixture_circle_copy");
        let duplicate = PluginError::DuplicateId("fixture.circle");
        assert!(
            matches!(&copy, Err(HostError::Plugin(error)) if *error == duplicate),
            "{copy:?}"
        );
        self.assert_active(&["fixture.shapes", "fixture.circle"]);
        self.host.unload(&mut self.engine, "fixture_circle_copy");
    }

    fn forgets_unloaded_plugins(&mut self) {
        assert!(self.host.unload(&mut self.engine, CIRCLE));
        assert!(!self.host.unload(&mut self.engine, CIRCLE));
        assert!(self.engine.uninstall("fixture.new_name"));
        self.build.deliver(&[CIRCLE, RENAMED]);
        self.assert_reloads(&[]);
        assert_eq!(self.engine.plugins().count(), 1);
    }

    /// They use more libraries than the ones made for this test.
    ///
    /// The camera, the meshes and the lights bring what they have to draw.
    fn loads_the_plugins_of_the_engine(&mut self) {
        for name in ENGINE_PLUGINS {
            self.build.deliver(&[name]);
            self.load(name).expect("the plugin loads");
        }
        self.assert_active(ENGINE_PLUGINS);
        let extensions = self.engine.world().resource::<Extensions>();
        let extensions = extensions.expect("the engine has extensions");
        assert_eq!(extensions.get::<Extractors>().count(), 3);
        assert_eq!(extensions.get::<RenderNodes>().count(), 2);
    }

    /// Loads a plugin.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of its crate.
    fn load(&mut self, name: &str) -> Result<(), HostError> {
        self.host.load(&mut self.engine, name)
    }

    fn reload(&mut self) -> Reload {
        self.host.reload_changed(&mut self.engine)
    }

    /// Checks that these plugins are the ones that reload, without any error.
    ///
    /// # Arguments
    ///
    /// * `names` - The names of their crates.
    fn assert_reloads(&mut self, names: &[&str]) {
        let reload = self.reload();
        assert!(reload.errors.is_empty(), "{:?}", reload.errors);
        assert_eq!(reload.reloaded, names);
    }

    /// Runs frames, that must not fail.
    ///
    /// # Arguments
    ///
    /// * `count` - How many of them.
    fn run_frames(&mut self, count: usize) {
        for _ in 0..count {
            let failures = self.engine.update(FRAME);
            assert!(failures.is_empty(), "{failures:?}");
        }
    }

    /// Checks that plugins are running.
    ///
    /// # Arguments
    ///
    /// * `plugins` - The ids of the plugins.
    fn assert_active(&self, plugins: &[&str]) {
        for plugin in plugins {
            let state = self.engine.plugin_state(plugin);
            assert_eq!(state, Some(&PluginState::Active), "{plugin}");
        }
    }

    /// A field of the shape. The host does not know the type of the component, only its
    /// id.
    ///
    /// # Arguments
    ///
    /// * `shape` - The entity of the shape.
    /// * `field` - The name of the field.
    fn read(&self, shape: Entity, field: &str) -> Value {
        let value = self.engine.world().value(shape, "fixture.shape");
        let value = value.expect("the shape still exists");
        value.expect("the shape can be saved")[field].clone()
    }
}
