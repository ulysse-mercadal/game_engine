//! Shows what is protected from the brushes that sculpt, and the groups of faces, over the image of the scene.

mod groups;
mod mask;
mod over;
mod values;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use groups::Groups;
use mask::Mask;
use over::OverKind;
use render_api::{Extractors, RenderNodes};
use std::marker::PhantomData;
use values::{ExtractGroups, ExtractMask};

#[derive(Default)]
struct SculptView;

export_plugin!(SculptView);

impl LogicPlugin for SculptView {
    fn manifest(&self) -> Manifest {
        Manifest::new("sculpt_view", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<Extractors>(Box::new(ExtractMask));
        registrar.provide::<Extractors>(Box::new(ExtractGroups));
        registrar.provide::<RenderNodes>(Box::new(OverKind::<Mask>(PhantomData)));
        registrar.provide::<RenderNodes>(Box::new(OverKind::<Groups>(PhantomData)));
    }
}
