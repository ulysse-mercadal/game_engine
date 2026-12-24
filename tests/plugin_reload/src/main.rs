//! Loads real plugin libraries, rebuilds them while the engine runs, and checks
//! that the new code takes over without losing data.
//!
//! Usage: `plugin_reload <library directory> <build command>...`

use engine::{Engine, PluginState};
use engine_api::ecs::{Entity, Value};
use libloading::library_filename;
use plugin_host::{HostError, PluginHost, Reload};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

const FRAME: Duration = Duration::from_millis(16);
/// It stays watched, but must never hold back the plugins that work.
const REFUSED_PLUGIN: &str = "fixture_other_build";

fn main() {
    let mut arguments = std::env::args().skip(1);
    let directory = PathBuf::from(arguments.next().expect("missing library directory"));
    let build = Build {
        command: arguments.collect(),
    };

    let mut engine = Engine::default();
    let mut host = PluginHost::new(&directory).expect("a temporary directory can be created");
    refuses_libraries_it_cannot_run(&mut host, &mut engine);
    let shape = loads_plugins_in_any_order(&mut host, &mut engine);
    build.run(true);
    touch_library(&directory, REFUSED_PLUGIN);
    swaps_rebuilt_plugins(&mut host, &mut engine, shape);
    build.run(false);
    touch_library(&directory, REFUSED_PLUGIN);
    recovers_from_a_broken_plugin(&mut host, &mut engine, shape);
    println!("plugin reload works");
}

fn refuses_libraries_it_cannot_run(host: &mut PluginHost, engine: &mut Engine) {
    let other_build = host.load(engine, REFUSED_PLUGIN);
    assert!(matches!(other_build, Err(HostError::IncompatibleBuild(_))));
    let not_a_plugin = host.load(engine, "engine_api");
    assert!(matches!(not_a_plugin, Err(HostError::Load { .. })));
    let missing = host.load(engine, "fixture_missing");
    assert!(matches!(missing, Err(HostError::Io { .. })));
    assert_eq!(engine.plugins().count(), 0);
}

/// Returns the entity spawned for the shape that the child plugin brings.
fn loads_plugins_in_any_order(host: &mut PluginHost, engine: &mut Engine) -> Entity {
    for name in ["fixture_circle", "fixture_shapes"] {
        host.load(engine, name).expect("the plugin loads");
    }
    assert_active(engine, &["fixture.shapes", "fixture.circle"]);

    run_frames(engine, 3);
    let entities: Vec<_> = engine.world().entities().collect();
    let [shape] = entities[..] else {
        panic!("expected a single shape, got {entities:?}");
    };
    assert_eq!(read(engine, shape, "name"), "circle");
    assert_eq!(read(engine, shape, "frames"), 2);
    shape
}

/// The second version changes the layout of `Shape`, and breaks the child.
fn swaps_rebuilt_plugins(host: &mut PluginHost, engine: &mut Engine, shape: Entity) {
    let start = Instant::now();
    let reload = host.reload_changed(engine);
    println!("reload took {:?}", start.elapsed());
    assert_only_refuses_other_build(&reload);
    assert_eq!(reload.reloaded, ["fixture_circle", "fixture_shapes"]);
    assert_active(engine, &["fixture.shapes", "fixture.circle"]);
    assert_eq!(read(engine, shape, "frames"), 2);
    assert_eq!(read(engine, shape, "area"), 0.0);

    // The child panics here, from its own library.
    run_frames(engine, 1);
    assert_active(engine, &["fixture.shapes"]);
    let state = engine.plugin_state("fixture.circle");
    let Some(PluginState::Failed(reason)) = state else {
        panic!("the broken plugin should be stopped, it is {state:?}");
    };
    assert!(reason.contains("circles are broken"), "{reason}");
    assert_eq!(read(engine, shape, "frames"), 3);

    let unchanged = host.reload_changed(engine);
    assert!(unchanged.reloaded.is_empty() && unchanged.errors.is_empty());
}

fn recovers_from_a_broken_plugin(host: &mut PluginHost, engine: &mut Engine, shape: Entity) {
    let reload = host.reload_changed(engine);
    assert_only_refuses_other_build(&reload);
    assert_active(engine, &["fixture.shapes", "fixture.circle"]);
    run_frames(engine, 1);
    assert_active(engine, &["fixture.shapes", "fixture.circle"]);
    assert_eq!(read(engine, shape, "frames"), 4);
    assert_eq!(engine.world().entity_count(), 1);
}

fn assert_only_refuses_other_build(reload: &Reload) {
    let errors = &reload.errors;
    assert!(
        matches!(errors[..], [HostError::IncompatibleBuild(_)]),
        "{errors:?}"
    );
}

/// Makes a library look rebuilt.
fn touch_library(directory: &Path, name: &str) {
    let path = directory.join(library_filename(name));
    let file = File::options().write(true).open(path);
    let file = file.expect("the library exists");
    file.set_modified(SystemTime::now())
        .expect("the library can be touched");
}

fn run_frames(engine: &mut Engine, count: usize) {
    for _ in 0..count {
        let failures = engine.update(FRAME);
        assert!(failures.is_empty(), "{failures:?}");
    }
}

fn assert_active(engine: &Engine, plugins: &[&str]) {
    for plugin in plugins {
        let state = engine.plugin_state(plugin);
        assert_eq!(state, Some(&PluginState::Active), "{plugin}");
    }
}

/// The host does not know the type of the component, only its id.
fn read(engine: &Engine, shape: Entity, field: &str) -> Value {
    let value = engine.world().value(shape, "fixture.shape");
    let value = value.expect("the shape still exists");
    value.expect("the shape can be saved")[field].clone()
}

struct Build {
    command: Vec<String>,
}

impl Build {
    fn run(&self, second_version: bool) {
        let mut command = Command::new(&self.command[0]);
        command.args(&self.command[1..]);
        if second_version {
            command.env("FIXTURE_SECOND_VERSION", "1");
        } else {
            command.env_remove("FIXTURE_SECOND_VERSION");
        }
        let status = command.status().expect("the build command runs");
        assert!(status.success(), "the build failed");
    }
}
