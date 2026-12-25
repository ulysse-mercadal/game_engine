//! What the user can do to the texture coordinates of the faces that are selected: unfold them,
//! project an image on them, and arrange them in the image.

mod arrange;
mod common;
mod project;
mod unfold;

pub use arrange::{Arrange, Evened, FillEach, SeamsFromIslands};
pub use project::{ProjectAround, ProjectBox, ProjectFlat, ProjectSmart};
pub use unfold::Unfold;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use modeling_types::provide_operation;

#[derive(Default)]
struct UvPlugin;

export_plugin!(UvPlugin);

impl LogicPlugin for UvPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("uv", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_operation::<Unfold>(registrar);
        provide_operation::<ProjectSmart>(registrar);
        provide_operation::<ProjectBox>(registrar);
        provide_operation::<ProjectAround>(registrar);
        provide_operation::<ProjectFlat>(registrar);
        provide_operation::<FillEach>(registrar);
        provide_operation::<Arrange>(registrar);
        provide_operation::<Evened>(registrar);
        provide_operation::<SeamsFromIslands>(registrar);
    }
}
