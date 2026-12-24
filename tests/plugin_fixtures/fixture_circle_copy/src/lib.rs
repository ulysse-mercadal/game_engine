//! Copy of the circle plugin that kept its id by mistake.

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};

#[derive(Default)]
struct CopyPlugin;

export_plugin!(CopyPlugin);

impl LogicPlugin for CopyPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("fixture.circle", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, _registrar: &mut LogicRegistrar) {}
}
