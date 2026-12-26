//! Lets scenes have notes.

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use notes_types::Notes;

#[derive(Default)]
struct NotesPlugin;

export_plugin!(NotesPlugin);

impl LogicPlugin for NotesPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("notes", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<Notes>();
    }
}
