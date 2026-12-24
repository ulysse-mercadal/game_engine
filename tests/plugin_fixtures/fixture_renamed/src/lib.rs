//! Plugin whose id changes in its second version.

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};

#[derive(Default)]
struct RenamedPlugin;

export_plugin!(RenamedPlugin);

impl LogicPlugin for RenamedPlugin {
    fn manifest(&self) -> Manifest {
        let id = if cfg!(second_version) {
            "fixture.new_name"
        } else {
            "fixture.old_name"
        };
        Manifest::new(id, env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, _registrar: &mut LogicRegistrar) {}
}
