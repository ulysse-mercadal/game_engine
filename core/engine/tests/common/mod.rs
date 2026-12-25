//! Plugins made of closures, for the tests.

use ecs::{Access, FnSystem, SystemContext};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest};
use std::time::Duration;

pub const FRAME: Duration = Duration::from_millis(16);

type Register = Box<dyn Fn(&mut LogicRegistrar) + Send + Sync>;

struct TestPlugin {
    manifest: Manifest,
    register: Register,
}

impl LogicPlugin for TestPlugin {
    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        (self.register)(registrar);
    }
}

/// A plugin made from a function.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `dependencies` - Ids of the plugins that it needs.
/// * `register` - What it declares.
pub fn plugin(
    id: &'static str,
    dependencies: &[&'static str],
    register: impl Fn(&mut LogicRegistrar) + Send + Sync + 'static,
) -> Box<dyn LogicPlugin> {
    let mut manifest = Manifest::new(id, "1.0.0");
    manifest.dependencies = dependencies.to_vec();
    Box::new(TestPlugin {
        manifest,
        register: Box::new(register),
    })
}

/// A system that does nothing.
///
/// # Arguments
///
/// * `name` - Its name.
pub fn idle(name: &str) -> FnSystem<impl FnMut(&mut SystemContext<'_>) + use<>> {
    FnSystem::new(name, Access::new(), |_| {})
}
