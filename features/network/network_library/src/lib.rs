//! What protocols are made of: usual kinds of fields, and usual functions for scripts.

mod fields;
mod functions;
mod numbers;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};

#[derive(Default)]
struct LibraryPlugin;

export_plugin!(LibraryPlugin);

impl LogicPlugin for LibraryPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("network_library", env!("CARGO_PKG_VERSION")).depends_on("network")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        numbers::register(registrar);
        fields::register(registrar);
        functions::register(registrar);
    }
}
